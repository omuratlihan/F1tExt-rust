#requires -Version 7.6
# Run once on the disposable runner, after the workflow's independent Git checks.
param([string]$DiagnosticTag='')
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/diagnostics.ps1"
$setupTrace = @{tag=$DiagnosticTag;stage='';failed=$false}
Start-SetupStage 'import.hosted'
try { . "$PSScriptRoot/hosted.ps1" }
catch { Stop-SetupStage $_; throw }

function Invoke-Acquisition([string]$name,[string]$program,[string[]]$arguments,[int]$seconds=300,
                            [hashtable]$environment=@{}) {
    $operation = switch ($name) {
        rust { 'rustup.install' }
        fetch { 'cargo.fetch' }
        offline { 'cargo.offline' }
        { $_ -in 'init','ports','checkout' } { "git.$name" }
        { $_ -in 'environment','install' } { "vcpkg.$name" }
        default { 'native' }
    }
    Start-SetupStage $operation
    $run.stage = $name
    $logs = New-OwnedDirectory "$ev/$name"
    try { Invoke-CommandStep $name $program $arguments $logs -Seconds $seconds -Environment $environment }
    catch {
        $problem = $_
        $detail = 'no process result'
        try {
            $step = $run.steps[-1]
            if ($step.name -ceq $name -and $null -ne $step.exit) {
                $detail = "child-exit=$($step.exit)"
                $detail += " $(Get-NativeHint $logs)"
            }
        } catch {}
        Stop-SetupStage $problem $detail
        throw
    }
}

function Invoke-Bootstrap {
    Start-SetupStage 'git.source'
    $run.source = Get-Source
    Start-SetupStage 'dispatch'
    $run.dispatch = Get-Dispatch $run.source
    $run.stage = 'MSVC and SDK preflight'
    $policy = Get-WindowsPolicy $run.dispatch.profile
    Start-SetupStage 'msvc.sdk' "profile=$($policy.id)"
    try { $windows = Get-WindowsProfile $policy.id }
    catch {
        $problem = $_
        $profileHint = "profile=$($policy.id) expected MSVC $($policy.toolset) cl $($policy.compiler) link $($policy.linker) SDK $($policy.sdk)"
        if ($setupTrace.tag) { try { $profileHint += " $(Get-CompilerHint $policy)" } catch {} }
        Stop-SetupStage $problem $profileHint
        throw
    }
    $run.stage = 'session input API'
    Start-SetupStage 'session.interop' "cl=$($windows.compiler) link=$($windows.linker) SDK=$($windows.version)"
    Add-Type -Path "$Repo/scripts/lib/Window.cs"
    Start-SetupStage 'session.query'
    Assert-SessionQuery
    $run.sessionQuery = $true

    $run.stage = 'exclusive dependency directories'
    Start-SetupStage 'vcpkg.directory'
    $root = New-OwnedDirectory $env:VCPKG_ROOT
    Start-SetupStage 'cargo.directory'
    $null = New-OwnedDirectory $env:CARGO_HOME
    Start-SetupStage 'rustup.directory'
    $null = New-OwnedDirectory $env:RUSTUP_HOME
    $release = "1.100.1-$Target"
    Invoke-Acquisition rust rustup.exe @('toolchain','install',$release,'--profile','minimal',
        '--component','clippy,rustfmt','--no-self-update') 600
    Start-SetupStage 'rust.verify'
    $run.rust = Get-RustProfile
    if ($run.rust.toolchain -cne $release) { throw 'Pinned toolchain unavailable' }
    $cargo = "$($run.rust.bin)/cargo.exe"
    $rustEnv = @{ RUSTUP_TOOLCHAIN=$release; RUSTC="$($run.rust.bin)\rustc.exe"; PATH="$($run.rust.bin);$env:PATH" }
    Invoke-Acquisition fetch $cargo @('fetch','--locked','--target',$Target) 600 $rustEnv
    Invoke-Acquisition offline $cargo @('metadata','--locked','--offline','--format-version','1','--filter-platform',$Target) 120 $rustEnv
    Start-SetupStage 'cargo.recheck'
    Assert-Source $run.source (Get-Source)

    Invoke-Acquisition init git.exe @('-C',$root,'init','--quiet')
    Invoke-Acquisition ports git.exe @('-C',$root,'fetch','--quiet','--depth=1','--no-tags',
        'https://github.com/microsoft/vcpkg.git',$VcpkgRevision)
    Invoke-Acquisition checkout git.exe @('-C',$root,'checkout','--quiet','--detach',$VcpkgRevision)
    Start-SetupStage 'vcpkg.download'
    $run.stage = 'vcpkg tool download and provenance'
    $tool = "$root/vcpkg.exe"
    Invoke-WebRequest -Uri 'https://github.com/microsoft/vcpkg-tool/releases/download/2026-11-30/vcpkg.exe' -OutFile $tool -MaximumRetryCount 0
    Start-SetupStage 'vcpkg.provenance'
    Assert-VcpkgCheckout $root
    Assert-EmptyNativeTree $root
    $vs = [IO.Path]::GetFullPath("$($windows.tools)/../../../..")
    $build = @{VCPKG_VISUAL_STUDIO_PATH=$vs}
    $options = @('--classic','--host-triplet=x64-windows','--disable-metrics','--binarysource=clear')
    $query = 'set INCLUDE && set LIB && set WindowsSDKVersion && set VCToolsInstallDir && where.exe cl.exe && where.exe link.exe && where.exe rc.exe'
    Invoke-Acquisition environment $tool (@('env',$query,'--triplet=x64-windows-static')+$options) 300 $build
    $run.stage = 'vcpkg compiler and SDK environment'
    Start-SetupStage 'vcpkg.search-paths'
    Assert-VcpkgEnvironment (Get-Content -LiteralPath "$ev/environment/stdout.log") $windows

    # The environment probe can create empty directories. No prior package or build is allowed.
    Assert-EmptyNativeTree $root
    $run.emptyTree = $true
    Assert-Source $run.source (Get-Source)
    $port = 'freetype[brotli,bzip2,png,zlib]:x64-windows-static'
    Invoke-Acquisition install $tool (@('install',$port)+$options) 1500 $build
    Start-SetupStage 'vcpkg.packages'
    Assert-VcpkgCheckout $root
    $run.stage = 'fresh build records and package verification'
    $run.native = Get-NativeProfile $policy.id
    if ((Get-Json (Get-WindowsProfile $policy.id)) -cne (Get-Json $windows)) { throw 'Windows profile changed' }
    Start-SetupStage 'vcpkg.abi'
    $run.build = Get-NativeBuildProof $run.native
    Assert-Source $run.source (Get-Source)
}

if ($MyInvocation.InvocationName -ne '.') {
    try {
        Start-SetupStage 'hosted.paths'
        Set-HostedPaths
        Start-SetupStage 'receipt.create'
        $null = Invoke-Attempt bootstrap 'Fresh Windows toolchain and dependencies' {
            $run.stage = 'source identity'
            try { Invoke-Bootstrap }
            catch { Stop-SetupStage $_; throw }
            Start-SetupStage 'receipt'
        }
        Start-SetupStage ''
    } catch { Stop-SetupStage $_; throw }
}
