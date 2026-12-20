#requires -Version 7.6
# Run once on the disposable runner, after the workflow's independent Git checks.
. "$PSScriptRoot/hosted.ps1"

function Invoke-Acquisition([string]$name,[string]$program,[string[]]$arguments,[int]$seconds=300,
                            [hashtable]$environment=@{}) {
    $run.stage = $name
    $logs = New-OwnedDirectory "$ev/$name"
    Invoke-CommandStep $name $program $arguments $logs -Seconds $seconds -Environment $environment
}

function Invoke-Bootstrap {
    $run.source = Get-Source
    $run.dispatch = Get-Dispatch $run.source
    $run.stage = 'MSVC and SDK preflight'
    $windows = Get-WindowsProfile
    $run.stage = 'session input API'
    Add-Type -Path "$Repo/scripts/lib/Window.cs"
    Assert-SessionQuery
    $run.sessionQuery = $true

    $run.stage = 'exclusive dependency directories'
    $root = New-OwnedDirectory $env:VCPKG_ROOT
    $null = New-OwnedDirectory $env:CARGO_HOME
    $null = New-OwnedDirectory $env:RUSTUP_HOME
    $release = "1.100.1-$Target"
    Invoke-Acquisition rust rustup.exe @('toolchain','install',$release,'--profile','minimal',
        '--component','clippy,rustfmt','--no-self-update') 600
    $run.rust = Get-RustProfile
    if ($run.rust.toolchain -cne $release) { throw 'Pinned toolchain unavailable' }
    $cargo = "$($run.rust.bin)/cargo.exe"
    $rustEnv = @{ RUSTUP_TOOLCHAIN=$release; RUSTC="$($run.rust.bin)\rustc.exe"; PATH="$($run.rust.bin);$env:PATH" }
    Invoke-Acquisition fetch $cargo @('fetch','--locked','--target',$Target) 600 $rustEnv
    Invoke-Acquisition offline $cargo @('metadata','--locked','--offline','--format-version','1','--filter-platform',$Target) 120 $rustEnv
    Assert-Source $run.source (Get-Source)

    Invoke-Acquisition init git.exe @('-C',$root,'init','--quiet')
    Invoke-Acquisition ports git.exe @('-C',$root,'fetch','--quiet','--depth=1','--no-tags',
        'https://github.com/microsoft/vcpkg.git',$VcpkgRevision)
    Invoke-Acquisition checkout git.exe @('-C',$root,'checkout','--quiet','--detach',$VcpkgRevision)
    $run.stage = 'vcpkg tool download and provenance'
    $tool = "$root/vcpkg.exe"
    Invoke-WebRequest -Uri 'https://github.com/microsoft/vcpkg-tool/releases/download/2026-11-30/vcpkg.exe' -OutFile $tool -MaximumRetryCount 0
    Assert-VcpkgCheckout $root
    Assert-EmptyNativeTree $root
    $vs = [IO.Path]::GetFullPath("$($windows.tools)/../../../..")
    $build = @{VCPKG_VISUAL_STUDIO_PATH=$vs}
    $options = @('--classic','--host-triplet=x64-windows','--disable-metrics','--binarysource=clear')
    $query = 'set INCLUDE && set LIB && set WindowsSDKVersion && set VCToolsInstallDir && where.exe cl.exe && where.exe link.exe && where.exe rc.exe'
    Invoke-Acquisition environment $tool (@('env',$query,'--triplet=x64-windows-static')+$options) 300 $build
    $run.stage = 'vcpkg compiler and SDK environment'
    Assert-VcpkgEnvironment (Get-Content -LiteralPath "$ev/environment/stdout.log") $windows

    # The environment probe can create empty directories. No prior package or build is allowed.
    Assert-EmptyNativeTree $root
    $run.emptyTree = $true
    Assert-Source $run.source (Get-Source)
    $port = 'freetype[brotli,bzip2,png,zlib]:x64-windows-static'
    Invoke-Acquisition install $tool (@('install',$port)+$options) 1500 $build
    Assert-VcpkgCheckout $root
    $run.stage = 'fresh build records and package verification'
    $run.native = Get-NativeProfile
    if ((Get-Json (Get-WindowsProfile)) -cne (Get-Json $windows)) { throw 'Windows profile changed' }
    $run.build = Get-NativeBuildProof $run.native
    Assert-Source $run.source (Get-Source)
}

if ($MyInvocation.InvocationName -ne '.') {
    Set-HostedPaths
    $null = Invoke-Attempt bootstrap 'Fresh Windows toolchain and dependencies' {
        $run.stage = 'source identity'
        try { Invoke-Bootstrap }
        catch {
            # Keep paths, detailed diagnostics and tool output on the disposable machine.
            Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Value "Bootstrap failed during $($run.stage)."
            throw
        }
    }
}
