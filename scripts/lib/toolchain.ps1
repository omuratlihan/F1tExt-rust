# The verified Windows profile uses explicit tool paths, even without VS installer registration.
function Get-RustProfile {
    $guard = @{RUSTUP_AUTO_INSTALL='0'}
    $version = '1.100.1'
    $pin = [IO.File]::ReadAllText("$Repo/rust-toolchain.toml")
    if ($pin -notmatch '(?m)^channel = "1\.100\.1"\r?$') { throw 'Unreviewed Rust pin' }
    $installed = (Read-Tool rustup.exe @('toolchain','list') $guard) -split '\r?\n' |
        ForEach-Object { ($_ -split '\s')[0] }
    $selected = "$version-$Target"
    $origin = 'installed release'
    try {
        $active = Read-Tool rustup.exe @('show','active-toolchain') $guard
        $selected = ($active -split '\s')[0]
        $origin = 'active toolchain or override'
    } catch {
        if ($env:RUSTUP_TOOLCHAIN -or $_.Exception.Message -notlike "*$selected*not installed*rust-toolchain.toml*" -or
            $selected -in $installed) { throw }
        $selected = "stable-$Target"
        $origin = 'installed stable alias subject to exact release checks'
    }
    if ($selected -cnotin $installed -or $selected -cnotin "$version-$Target","stable-$Target") {
        throw "Unapproved or missing toolchain $selected"
    }
    $guard.RUSTUP_TOOLCHAIN = $selected
    $bin = Split-Path (Read-Tool rustup.exe @('which','--toolchain',$selected,'rustc') $guard)
    $guard.PATH = "$bin;$env:PATH"
    $rust = [ordered]@{
        selection=$origin; toolchain=$selected; bin=$bin; target=$Target
        rustc=Read-Tool "$bin/rustc.exe" @('-vV') $guard
        cargo=Read-Tool "$bin/cargo.exe" @('-vV') $guard
        rustfmt=Read-Tool "$bin/rustfmt.exe" @('--version') $guard
        clippy=Read-Tool "$bin/clippy-driver.exe" @('--version') $guard
        hashes=[ordered]@{}
    }
    foreach ($name in 'rustc','cargo') {
        if ($rust[$name] -cnotmatch '(?m)^release: 1\.100\.1\r?$' -or $rust[$name] -cnotmatch "(?m)^host: $Target\r?$") {
            throw "$name release or host mismatch"
        }
    }
    if ($rust.clippy -cnotmatch '^clippy 0\.1\.100 ' -or $rust.rustfmt -cnotmatch '^rustfmt 1\.11\.0-stable ') {
        throw 'Unexpected Clippy or rustfmt component'
    }
    foreach ($tool in 'rustc','cargo','rustfmt','cargo-fmt','cargo-clippy','clippy-driver') {
        $rust.hashes[$tool] = Get-Sha "$bin/$tool.exe"
    }
    $rust
}

function Get-VcpkgProfile {
    if (!$env:VCPKG_ROOT -or ![IO.Path]::IsPathFullyQualified($env:VCPKG_ROOT)) { throw 'Absolute VCPKG_ROOT required' }
    $k = (Get-Item -LiteralPath $env:VCPKG_ROOT).FullName
    if ([IO.Path]::GetFullPath((Read-Tool git.exe @('-C',$k,'rev-parse','--show-toplevel'))) -ne $k) {
        throw 'Unexpected vcpkg checkout'
    }
    $triplet = 'x64-windows-static'
    $db = "$k/installed/vcpkg"
    if (Get-ChildItem -LiteralPath "$db/updates" -File -Force) { throw 'Pending vcpkg status updates' }
    $state = [ordered]@{
        root=$k; triplet=$triplet; packageOrigin='recorded locally, producing checkout not proven'
        revision=Read-Tool git.exe @('-C',$k,'rev-parse','HEAD')
        dirty=!!(Read-Tool git.exe @('--no-optional-locks','-C',$k,'status','--short','--untracked-files=normal'))
        hashes=[ordered]@{'vcpkg.exe'=Get-Sha "$k/vcpkg.exe";'installed/vcpkg/status'=Get-Sha "$db/status"}
        packages=[ordered]@{}
    }
    $rows = foreach ($record in ([IO.File]::ReadAllText("$db/status") -split '\r?\n\r?\n')) {
        $fields = @{}
        foreach ($line in $record -split '\r?\n') {
            if ($line -cmatch '^([\w-]+): (.*)$') { $fields[$Matches[1]] = $Matches[2] }
        }
        if ($fields['Status'] -ceq 'install ok installed') { $fields }
    }
    foreach ($name in 'freetype','brotli','bzip2','libpng','zlib','vcpkg-cmake','vcpkg-cmake-config') {
        $arch = if ($name.StartsWith('vcpkg-')) { 'x64-windows' } else { $triplet }
        $group = @($rows | Where-Object { $_.Package -ceq $name -and $_.Architecture -ceq $arch })
        $base = @($group | Where-Object { !$_['Feature'] })
        if ($base.Count -ne 1) { throw "Missing or ambiguous $name $arch" }
        $pkg = $base[0]
        $share = "installed/$arch/share/$name"
        $abi = "$share/vcpkg_abi_info.txt"
        $spdx = "$share/vcpkg.spdx.json"
        $list = "installed/vcpkg/info/$($name)_$($pkg.Version)_$arch.list"
        foreach ($relative in $abi,$spdx,$list) { $state.hashes[$relative] = Get-Sha "$k/$relative" }
        $manifest = Read-JsonFile "$k/$spdx"
        $version = $pkg.Version
        if ($pkg['Port-Version']) { $version += "#$($pkg['Port-Version'])" }
        $owned = [IO.File]::ReadAllLines("$k/$list")
        if ($pkg.Abi -ne $state.hashes[$abi] -or $manifest.name -cne "$($name):$arch@$version $($pkg.Abi)") {
            throw "ABI or version mismatch $name"
        }
        $features = @($group | ForEach-Object { if ($_['Feature']) { $_.Feature } } | Sort-Object)
        $state.packages[$name] = [ordered]@{
            version=$pkg.Version; revision=[int]$pkg['Port-Version']; features=$features; arch=$arch
            abi=$pkg.Abi; recordedBy=$manifest.creationInfo.creators; recordedAt=$manifest.creationInfo.created
        }
        # Compare recorded binary files with installed bytes. BUILD_INFO and ordering hints
        # in packages/ can disappear after vcpkg cleanup. Never infer their history from HEAD.
        $built = "packages/$($name)_$arch"
        foreach ($item in $manifest.files) {
            if ($item.SPDXID -notlike 'SPDXRef-binary-file-*') { continue }
            if ($item.fileName -cnotmatch '^\./[\w./+-]+$' -or $item.fileName.Contains('..')) { throw 'Unsafe SPDX path' }
            $entry = "$arch/" + $item.fileName.Substring(2)
            $relative = "installed/$entry"
            if ($item.fileName -ceq './BUILD_INFO') {
                $relative = "$built/BUILD_INFO"
                if (!(Test-Path -LiteralPath "$k/$relative")) { continue }
            } elseif ($entry -cnotin $owned) { throw "Package file ownership $entry" }
            $sum = Get-Sha "$k/$relative"
            if (!($item.checksums | Where-Object { $_.algorithm -eq 'SHA256' -and $_.checksumValue -eq $sum })) {
                throw "SPDX mismatch $relative"
            }
            $state.hashes[$relative] = $sum
        }
        if (Test-Path -LiteralPath "$k/$built/BUILD_INFO") {
            $state.hashes["$built/BUILD_INFO"] = Get-Sha "$k/$built/BUILD_INFO"
            $info = [IO.File]::ReadAllText("$k/$built/BUILD_INFO")
            if ($arch -eq $triplet -and ($info -notmatch 'CRTLinkage: static' -or $info -notmatch 'LibraryLinkage: static')) {
                throw "Nonstatic build $name"
            }
        }
        if (Test-Path -LiteralPath "$k/$built/lib/pkgconfig") {
            foreach ($pc in Get-ChildItem -LiteralPath "$k/$built/lib/pkgconfig" -File -Filter '*.pc') {
                $state.hashes["$built/lib/pkgconfig/$($pc.Name)"] = Get-Sha $pc.FullName
            }
        }
    }
    $ft = $state.packages.freetype
    foreach ($header in 'ft2build.h','freetype/freetype.h') {
        if (!$state.hashes.Contains("installed/$triplet/include/$header")) { throw "Missing $header" }
    }
    if ($ft.version -cne '2.15.0' -or ($ft.features -join ',') -cne 'brotli,bzip2,png,zlib') { throw 'FreeType profile' }
    foreach ($lib in $NativeLibs) {
        if (!$state.hashes.Contains("installed/$triplet/lib/$lib.lib")) { throw "No verified $lib.lib" }
    }
    $state
}

$NativeLibs = 'freetype','libzs','libpng16','bz2','brotlidec','brotlienc','brotlicommon'
function Find-VisualStudio {
    $pf = [Environment]::GetFolderPath('ProgramFilesX86')
    $vswhere = "$pf\Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path -LiteralPath $vswhere) {
        (Read-Tool $vswhere @('-utf8','-products','*','-requires','Microsoft.VisualStudio.Component.VC.Tools.x86.x64',
            '-property','installationPath')) -split '\r?\n' | Where-Object { $_ }
    }
    foreach ($base in $pf,[Environment]::GetFolderPath('ProgramFiles')) {
        if (Test-Path -LiteralPath "$base/Microsoft Visual Studio") {
            Get-Item "$base/Microsoft Visual Studio/*/*" | Where-Object PSIsContainer | ForEach-Object FullName
        }
    }
}

# An installation directory and the file versions of the tools in it are
# different identities. Only the two complete pairs below are reviewed.
function Get-WindowsPolicy($profileId) {
    if ($profileId -isnot [string]) { throw 'Invalid Windows profile' }
    if ($profileId.Equals('local')) {
        $compiler = '19.52.37029.0'
        $linker = '14.52.37029.0'
    } elseif ($profileId.Equals('hosted-windows-2025')) {
        $compiler = '19.52.37032.0'
        $linker = '14.52.37032.0'
    } else { throw 'Invalid Windows profile' }
    [ordered]@{
        id=$profileId; toolset='14.52.37025'; compiler=$compiler; linker=$linker; sdk='10.0.26100.0'
    }
}

function Get-ToolsetCandidates([string[]]$installations,$policy) {
    $candidates = [Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($root in $installations) {
        $vc = [IO.Path]::GetFullPath("$root/VC/Tools/MSVC/$($policy.toolset)")
        if (Test-Path -LiteralPath "$vc/bin/Hostx64/x64/cl.exe" -PathType Leaf) { $null=$candidates.Add($vc) }
    }
    $candidates
}

function Resolve-Toolset([string[]]$installations,$policy) {
    $candidates = @(Get-ToolsetCandidates $installations $policy)
    if ($candidates.Count -ne 1) { throw "Need one VS x64 toolset $($policy.toolset)" }
    $candidates[0]
}

function Get-X64Version([string]$file) {
    for ($path = $file; $path; $path = [IO.Path]::GetDirectoryName($path)) { Assert-PlainPath $path }
    $stream = [IO.File]::OpenRead($file)
    try {
        $reader = [Reflection.PortableExecutable.PEReader]::new($stream)
        try {
            if ($reader.PEHeaders.CoffHeader.Machine -ne [Reflection.PortableExecutable.Machine]::Amd64) {
                throw 'Expected x64 Windows tool'
            }
        } finally { $reader.Dispose() }
    } finally { $stream.Dispose() }
    [Diagnostics.FileVersionInfo]::GetVersionInfo($file).FileVersion
}

function Assert-WindowsProfile($observed,$profileId,$trustedTools) {
    $policy = Get-WindowsPolicy $profileId
    if (!$policy.id.Equals($observed.profile) -or !$policy.compiler.Equals($observed.compiler) -or
        !$policy.linker.Equals($observed.linker) -or !$policy.sdk.Equals($observed.version)) {
        throw 'Unqualified compiler, linker or SDK'
    }
    if (!$trustedTools -or $observed.tools -ne $trustedTools -or $observed.bin -ne "$trustedTools\bin\Hostx64\x64" -or
        [IO.Path]::GetFileName($trustedTools) -cne $policy.toolset -or
        $observed.sdk -ne ([Environment]::GetFolderPath('ProgramFilesX86') + '\Windows Kits\10')) {
        throw 'Wrong Windows tool search path'
    }
}

# Must also work before vcpkg has installed anything.
function Get-WindowsProfile($profileId) {
    $policy = Get-WindowsPolicy $profileId
    $vc = Resolve-Toolset @(Find-VisualStudio) $policy
    $sdk = [Environment]::GetFolderPath('ProgramFilesX86') + '\Windows Kits\10'
    $ver = $policy.sdk
    $bin = "$vc\bin\Hostx64\x64"
    $result = [ordered]@{
        profile=$profileId; tools=$vc; bin=$bin; sdk=$sdk; version=$ver
        compiler=Get-X64Version "$bin\cl.exe"
        linker=Get-X64Version "$bin\link.exe"
        hashes=[ordered]@{}
    }
    Assert-WindowsProfile $result $profileId $vc
    $rc = "$sdk\bin\$ver\x64\rc.exe"
    $result.rcVersion = Get-X64Version $rc
    # SDK servicing can update the resource compiler's revision within this kit.
    $family = [regex]::Escape(([version]$ver).ToString(3))
    if ($result.rcVersion -cnotmatch "\A$family\.[0-9]+(?:\s|\z)") { throw 'Incompatible SDK resource compiler' }
    $result.hashes['rc.exe'] = Get-Sha $rc
    foreach ($file in 'cl.exe','c1.dll','c1xx.dll','c2.dll','lib.exe','link.exe') {
        $result.hashes[$file] = Get-Sha "$bin/$file"
    }
    foreach ($file in 'include/vector','lib/x64/libcmt.lib','lib/x64/libcpmt.lib','lib/x64/libvcruntime.lib') {
        $result.hashes[$file] = Get-Sha "$vc/$file"
    }
    foreach ($file in 'Include/ucrt/stdio.h','Include/um/Windows.h','Include/um/d3d11.h','Include/shared/dxgi.h','Lib/um/x64/d3d11.lib',
        'Lib/um/x64/dxgi.lib','Lib/um/x64/kernel32.lib','Lib/ucrt/x64/libucrt.lib') {
        $result.hashes[$file] = Get-Sha "$sdk/$($file.Split('/')[0])/$ver/$($file.Split('/',2)[1])"
    }
    $result
}

function Get-NativeProfile($profileId) {
    $result = Get-WindowsProfile $profileId
    $result.vcpkg = Get-VcpkgProfile
    if ($profileId -ceq 'hosted-windows-2025') {
        $result.vcpkg.packageOrigin = 'Job installation requires matching fresh build proof in the bootstrap receipt'
    }
    $result
}

function Assert-BuildEnvironment {
    $reject = '^(RUSTFLAGS|RUSTC.*|RUSTDOC.*|RUSTFMT|ARFLAGS.*|CRATE_CC_NO_DEFAULTS|RUST_TEST_THREADS|CARGO_(ENCODED_RUST.*|TARGET.*|BUILD_.*|PROFILE_.*)|' +
        'CC|CXX|AR|CL|_CL_|LINK|_LINK_|LIB|LIBPATH|INCLUDE|CFLAGS|CXXFLAGS|[A-Z_]*VCPKG.*|(?:CC|CXX|AR|CFLAGS|CXXFLAGS)_.*|HOST_.*|TARGET_.*)$'
    foreach ($var in [Environment]::GetEnvironmentVariables().Keys) {
        if ($var -match $reject -and $var -ne 'VCPKG_ROOT') { throw "Remove build override $var in this shell" }
    }
}

function Get-CargoRoot {
    $cargo=if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$env:USERPROFILE\.cargo" }
    if (![IO.Path]::IsPathFullyQualified($cargo)) { throw 'Cargo home must be absolute' }
    [IO.Path]::TrimEndingDirectorySeparator([IO.Path]::GetFullPath($cargo))
}

function Get-PrivateBuildFlags([string]$buildTarget) {
    # Encoded flags take precedence over .cargo/config.toml. Retain its required static CRT.
    # rustc matches literal separators and uses the last matching prefix.
    $flags=@('-C','target-feature=+crt-static','-C','link-arg=/PDBALTPATH:%_PDB%','-C','link-arg=/Brepro')
    $cargo=Get-CargoRoot
    # A private Cargo home may be inside the checkout. Apply the most
    # specific mapping last so its cache path never survives under /src.
    $maps=@(
        @($env:USERPROFILE,'/profile'),
        @($cargo,'/cargo'),
        @($Repo,'/src'),
        @($buildTarget,'/build')
    )
    foreach ($map in ($maps | Sort-Object -Stable -Property { $_[0].Length })) {
        if (![IO.Path]::IsPathFullyQualified($map[0]) -or $map[0] -match '[\x00-\x1f]') {
            throw 'Unsafe source path in compiler mapping'
        }
        foreach ($prefix in $map[0],$map[0].Replace('\','/')) {
            $flags += "--remap-path-prefix=$prefix=$($map[1])"
        }
    }
    $flags -join [char]31
}

function Get-BuildEnvironment($rust,$native,[string]$buildTarget) {
    Assert-BuildEnvironment
    $vc = $native.tools
    $sdk = $native.sdk
    $ver = $native.version
    $bin = $native.bin
    $build = @{
        RUSTUP_AUTO_INSTALL='0'; RUSTUP_TOOLCHAIN=$rust.toolchain; RUSTC="$($rust.bin)\rustc.exe"
        PATH="$($rust.bin);$bin;$sdk\bin\$ver\x64;$env:PATH"
        F1TEXT_RC="$sdk\bin\$ver\x64\rc.exe"
        INCLUDE="$Repo\native\verification;$vc\include;$sdk\Include\$ver\ucrt;$sdk\Include\$ver\shared;$sdk\Include\$ver\um;$sdk\Include\$ver\winrt"
        LIB="$vc\lib\x64;$sdk\Lib\$ver\ucrt\x64;$sdk\Lib\$ver\um\x64"
        CC_x86_64_pc_windows_msvc="$bin\cl.exe"; CXX_x86_64_pc_windows_msvc="$bin\cl.exe"
        AR_x86_64_pc_windows_msvc="$bin\lib.exe"; CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER="$bin\link.exe"
        VCPKGRS_TRIPLET='x64-windows-static'; CARGO_NET_OFFLINE='true'; CARGO_TARGET_DIR=$buildTarget
        CARGO_BUILD_BUILD_DIR=$buildTarget; CARGO_TERM_COLOR='never'; CARGO_BUILD_TARGET=$Target
        CARGO_ENCODED_RUSTFLAGS=Get-PrivateBuildFlags $buildTarget
        CXXFLAGS_x86_64_pc_windows_msvc='/FIf1text-assert.h'
    }
    if ($native.profile -eq 'local') { $build.CARGO_BUILD_JOBS='3' }
    $build
}
