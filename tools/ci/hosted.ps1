#requires -Version 7.6
# Functions only. The workflow verifies the checkout before loading project code.
. "$PSScriptRoot/../../scripts/lib/common.ps1"
. "$PSScriptRoot/../../scripts/lib/toolchain.ps1"
. "$PSScriptRoot/../../scripts/lib/core.ps1"

$VcpkgRevision = '1a063e61fef35178469e1f944d9b9cf794e41205'
$VcpkgToolHash = '7C4019759E715731E068FE689B91E3C95C0DD2D3E64DA80300C0E90CC3CA565B'

function Get-Dispatch($source) {
    Assert-HostedRunner
    $contacts = Read-Tool git.exe @('show','-s','--no-notes','--format=%ae%n%ce','HEAD')
    $account = "$env:GITHUB_ACTOR_ID+$env:GITHUB_ACTOR@users.noreply.github.com"
    if (!$env:GITHUB_ACTOR -or $env:GITHUB_ACTOR -cne $env:GITHUB_TRIGGERING_ACTOR -or
        $env:GITHUB_ACTOR_ID -cnotmatch '\A[1-9][0-9]*\z' -or $contacts.Replace("`r`n","`n") -cne "$account`n$account") {
        throw 'Unexpected dispatch operator'
    }
    $ref = 'refs/heads/ci/f1text-hosted-core'
    $repoName = 'omuratlihan/F1tExt-rust'
    if ($env:GITHUB_EVENT_NAME -cne 'workflow_dispatch' -or $env:GITHUB_REPOSITORY -cne $repoName -or
        $env:GITHUB_REF -cne $ref -or $env:GITHUB_WORKFLOW_REF -cne "$repoName/.github/workflows/windows-core.yml@$ref" -or
        $env:GITHUB_RUN_ATTEMPT -cne '1' -or $env:GITHUB_RUN_ID -cnotmatch '\A[1-9][0-9]*\z' -or
        $env:APPROVED_SHA -cnotmatch '\A[0-9a-f]{40}\z' -or $env:GITHUB_SHA -cne $env:APPROVED_SHA -or
        $env:GITHUB_WORKFLOW_SHA -cne $env:APPROVED_SHA -or $source.head -cne $env:APPROVED_SHA -or $source.dirty) {
        throw 'Unapproved dispatch or changed checkout'
    }
    if (!'hosted-windows-2025'.Equals($env:F1TEXT_WINDOWS_PROFILE)) { throw 'Invalid Windows profile for dispatch' }
    [ordered]@{
        profile=$env:F1TEXT_WINDOWS_PROFILE
        repository=$repoName; event=$env:GITHUB_EVENT_NAME; ref=$ref; approved=$env:APPROVED_SHA
        workflowRef=$env:GITHUB_WORKFLOW_REF; workflowSha=$env:GITHUB_WORKFLOW_SHA; checkout=$source.head
        sha=$env:GITHUB_SHA; runId=$env:GITHUB_RUN_ID; attempt=$env:GITHUB_RUN_ATTEMPT
        actor=$env:GITHUB_ACTOR; triggeringActor=$env:GITHUB_TRIGGERING_ACTOR; actorId=$env:GITHUB_ACTOR_ID
        image=$env:ImageOS; version=$env:ImageVersion
    }
}

function Assert-HostedRunner {
    if ($env:GITHUB_ACTIONS -cne 'true' -or $env:RUNNER_OS -cne 'Windows' -or
        $env:RUNNER_ENVIRONMENT -cne 'github-hosted' -or $env:RUNNER_ARCH -cne 'X64' -or
        !$env:ImageOS -or !$env:ImageVersion -or $PSVersionTable.PSVersion.ToString() -cne '7.6.11' -or
        ![IO.Path]::IsPathFullyQualified($env:RUNNER_TEMP)) { throw 'Unqualified runner' }
}

function Set-HostedPaths {
    Assert-HostedRunner
    $env:VCPKG_INSTALLATION_ROOT = $null
    $env:VCPKG_ROOT = Join-Path $env:RUNNER_TEMP 'f1t-vcpkg'
    $env:CARGO_HOME = Join-Path $env:RUNNER_TEMP 'f1t-cargo'
    $env:RUSTUP_HOME = Join-Path $env:RUNNER_TEMP 'f1t-rustup'
    $env:RUSTUP_AUTO_INSTALL = '0'
    $env:CARGO_NET_RETRY = '0'
    $env:GIT_TERMINAL_PROMPT = '0'
    Assert-BuildEnvironment
    $keys = Read-Tool git.exe @('config','--name-only','--list')
    if ($keys -match '(?m)^url\..*\.insteadof\r?$') { throw 'Unexpected Git source redirect' }
    if ([Environment]::GetEnvironmentVariables().Keys -match '^(RUSTUP_(DIST_SERVER|UPDATE_ROOT|TOOLCHAIN)|CARGO_(REGISTRY_.*|REGISTRIES_.*|SOURCE_.*|HTTP_.*)|X_VCPKG_.*)$') {
        throw 'Unexpected acquisition override'
    }
}

function Assert-SessionQuery([scriptblock]$read = { [DesktopState]::LastInput() }) {
    # A valid zero or wrapped DWORD is still a reading. This grants no reservation.
    if ((& $read) -isnot [uint32]) { throw 'Missing session input observation' }
}

function Assert-VcpkgCheckout([string]$root) {
    if ((Read-Tool git.exe @('-C',$root,'rev-parse','HEAD')) -cne $VcpkgRevision -or
        (Read-Tool git.exe @('-C',$root,'rev-parse','HEAD^{tree}')) -cne '3cb75150acafeb0723f876a55a6bc07408dbe9f8' -or
        (Read-Tool git.exe @('-C',$root,'rev-parse','--abbrev-ref','HEAD')) -cne 'HEAD' -or
        (Read-Tool git.exe @('-C',$root,'status','--porcelain','-uall')) -or
        (Get-Content -LiteralPath "$root/scripts/vcpkg-tool-metadata.txt" -First 1) -cne 'VCPKG_TOOL_RELEASE_TAG=2026-11-30' -or
        (Get-Sha "$root/vcpkg.exe") -cne $VcpkgToolHash) { throw 'Unexpected vcpkg source or tool' }
}

function Assert-EmptyNativeTree([string]$root) {
    foreach ($name in 'installed','packages','buildtrees') {
        $path = "$root/$name"
        if (Test-Path -LiteralPath $path) {
            if ((Get-Inventory $path).Count) { throw 'Native build tree already populated' }
        }
    }
}

function Assert-VcpkgEnvironment([string[]]$lines,$windows) {
    $vc = $windows.tools
    $sdk = $windows.sdk
    $ver = $windows.version
    foreach ($var in 'INCLUDE','LIB','WindowsSDKVersion','VCToolsInstallDir') {
        $row = @($lines -match "^$var=")
        if ($row.Count -ne 1) { throw "Missing vcpkg environment value $var" }
        $value = $row[0].Split('=',2)[1].TrimEnd('\')
        if ($var -eq 'WindowsSDKVersion') {
            if ($value -cne $ver) { throw 'Wrong vcpkg SDK' }
        } elseif ($var -eq 'VCToolsInstallDir') {
            if ([IO.Path]::GetFullPath($value) -ne $vc) { throw 'Wrong vcpkg toolset' }
        } else {
            $paths = @($value.Split(';',[StringSplitOptions]::RemoveEmptyEntries) | ForEach-Object { [IO.Path]::GetFullPath($_) })
            $required = if ($var -eq 'INCLUDE') {
                "$vc\include","$sdk\Include\$ver\ucrt","$sdk\Include\$ver\shared","$sdk\Include\$ver\um"
            } else { "$vc\lib\x64","$sdk\Lib\$ver\ucrt\x64","$sdk\Lib\$ver\um\x64" }
            foreach ($path in $required) {
                if ($path -notin $paths) { throw "Wrong vcpkg $var search path" }
            }
            $aux = [IO.Path]::GetFullPath("$vc/../../../Auxiliary/VS")
            $netfx = [IO.Path]::GetFullPath("$sdk/../NETFXSDK")
            foreach ($path in $paths) {
                if (!$path.StartsWith("$vc\",[StringComparison]::OrdinalIgnoreCase) -and
                    !$path.StartsWith("$aux\",[StringComparison]::OrdinalIgnoreCase) -and
                    !$path.StartsWith("$netfx\",[StringComparison]::OrdinalIgnoreCase) -and
                    !$path.StartsWith("$sdk\$var\$ver\",[StringComparison]::OrdinalIgnoreCase)) {
                    throw "Competing vcpkg search root in $var"
                }
                if ($var -eq 'LIB' -and $path -notmatch '\\x64\\?$') { throw 'Wrong vcpkg LIB architecture' }
            }
        }
    }
    foreach ($path in "$($windows.bin)\cl.exe","$($windows.bin)\link.exe","$sdk\bin\$ver\x64\rc.exe") {
        $suffix = [regex]::Escape([IO.Path]::GetFileName($path))
        $found = @($lines -match "(^|[\\/])$suffix$")
        if (!$found.Count -or $found[0] -ne $path) { throw 'Wrong vcpkg tool search order' }
    }
}

function Assert-PackageGraph($state) {
    $expected = [ordered]@{
        freetype='2.15.0#0/brotli,bzip2,png,zlib'; brotli='1.2.1#0/'; bzip2='1.0.8#6/tool'
        libpng='1.6.59#1/'; zlib='1.4#0/'; 'vcpkg-cmake'='2026-11-09#0/'; 'vcpkg-cmake-config'='2026-07-21#0/'
    }
    if ($state.triplet -cne 'x64-windows-static' -or $state.packages.Count -ne $expected.Count -or
        $state.dirty -or $state.revision -cne $VcpkgRevision -or
        $state.hashes['vcpkg.exe'] -cne $VcpkgToolHash) { throw 'Unexpected native inputs' }
    foreach ($name in $expected.Keys) {
        $pkg = $state.packages[$name]
        $arch = if ($name.StartsWith('vcpkg-')) { 'x64-windows' } else { 'x64-windows-static' }
        if (!$pkg -or $pkg.arch -cne $arch -or "$($pkg.version)#$($pkg.revision)/$($pkg.features -join ',')" -cne $expected[$name]) {
            throw "Unexpected package $name"
        }
    }
}

function Assert-NativeCommands($native,$name,$mode,$lines,$commands) {
    $bin = $native.bin
    $tools = @{
        C_COMPILER="$bin\cl.exe"; AR="$bin\lib.exe"; LINKER="$bin\link.exe"
        RC_COMPILER="$($native.sdk)\bin\$($native.version)\x64\rc.exe"
    }
    if ($lines -match '^CMAKE_CXX_COMPILER:') { $tools.CXX_COMPILER="$bin\cl.exe" }
    foreach ($tool in $tools.Keys) {
        $path = $tools[$tool].Replace('\','/')
        $entries = @($lines -match "^CMAKE_$($tool):")
        if ($entries.Count -ne 1 -or $entries[0] -ne "CMAKE_$($tool):FILEPATH=$path") {
            throw "Unexpected $tool for $name $mode"
        }
    }
    # Ninja may print several tools on one line. Remove only the exact
    # quoted selections, then reject any remaining invocation of these tools.
    # CMake's RC dependency scanner uses forward slashes for the cl path.
    $trace = ($commands -join "`n").Replace('/','\')
    foreach ($tool in 'cl','lib','link','rc') {
        $path = if ($tool -eq 'rc') { $tools.RC_COMPILER } else { "$bin\$tool.exe" }
        $other = $trace.Replace('"' + $path + '"','',[StringComparison]::OrdinalIgnoreCase)
        if ($other -match "(?<![\w.-])$tool\.exe\b" -or ($tool -in 'cl','lib' -and $other.Length -eq $trace.Length)) {
            throw "Wrong $tool search path in $name $mode"
        }
    }
    $compiles = @($commands -match '\\cl\.exe" ')
    $crt = if ($mode -eq 'dbg') { 'MTd' } else { 'MT' }
    $links = @($commands -match '\\link\.exe" ')
    if (!$compiles.Count -or
        (($name -eq 'brotli' -or ($name -eq 'bzip2' -and $mode -eq 'rel')) -and !$links.Count)) {
        throw "Missing build commands $name $mode"
    }
    foreach ($line in $compiles) {
        if ($line -notmatch "\s[-/]$crt\s" -or $line -match '\s[-/]MDd?\s') { throw "Wrong compiler or CRT $name $mode" }
    }
}

function Get-NativeBuildProof($native) {
    $state = $native.vcpkg
    Assert-PackageGraph $state
    $root = $state.root
    $db = "$root/installed/vcpkg"
    $lists = @(Get-ChildItem -LiteralPath "$db/info" -File -Filter '*.list')
    $records = @(Get-Content -LiteralPath "$db/status" | Where-Object { $_ -cmatch '^Package: ' })
    if ($lists.Count -ne 7 -or $records.Count -ne 12) { throw 'Unexpected native package inventory' }
    $hashes = [ordered]@{}
    foreach ($file in 'triplets/x64-windows-static.cmake','triplets/x64-windows.cmake','scripts/toolchains/windows.cmake') {
        $hashes[$file] = Get-Sha "$root/$file"
    }
    foreach ($name in $state.packages.Keys) {
        $pkg = $state.packages[$name]
        $arch = $pkg.arch
        $abi = "buildtrees/$name/$arch.vcpkg_abi_info.txt"
        $hashes[$abi] = Get-Sha "$root/$abi"
        $buildInfo = "packages/$($name)_$arch/BUILD_INFO"
        if ($hashes[$abi] -ne $pkg.abi -or !$state.hashes[$buildInfo] -or
            ($pkg.recordedBy -join ',') -cnotmatch '^Tool: vcpkg-2026-11-30-[0-9a-f]{40}$') { throw "Missing fresh build identity $name" }
        if ($arch -eq 'x64-windows') { continue }
        foreach ($mode in 'dbg','rel') {
            $cache = "buildtrees/$name/config-$arch-$mode-CMakeCache.txt.log"
            $log = "buildtrees/$name/install-$arch-$mode-out.log"
            $hashes[$cache] = Get-Sha "$root/$cache"
            $hashes[$log] = Get-Sha "$root/$log"
            $lines = Get-Content -LiteralPath "$root/$cache"
            $commands = Get-Content -LiteralPath "$root/$log"
            Assert-NativeCommands $native $name $mode $lines $commands
        }
    }
    $hashes
}

function Get-OnlyAttempt([string]$kind) {
    $items = @(Get-ChildItem -LiteralPath $Artifacts -Directory -Filter "$kind-*")
    if ($items.Count -ne 1) { throw "Expected exactly one $kind attempt" }
    $items[0].Name
}

function Enter-HostedGate {
    Set-HostedPaths
    $source = Get-Source
    $dispatch = Get-Dispatch $source
    $id = Get-OnlyAttempt bootstrap
    $setup = Import-Attempt $id bootstrap
    Assert-StepRecords $setup
    Assert-Source $setup.source $source
    if ((Get-Json $setup.dispatch) -cne (Get-Json $dispatch) -or
        ($setup.steps.name -join ',') -cne 'rust,fetch,offline,init,ports,checkout,environment,install' -or
        !$setup.sessionQuery -or !$setup.emptyTree) { throw 'Setup evidence mismatch' }
    Assert-VcpkgCheckout $env:VCPKG_ROOT
    $native = Get-NativeProfile $dispatch.profile
    if ((Get-Json $setup.native) -cne (Get-Json $native) -or
        (Get-Json $setup.build) -cne (Get-Json (Get-NativeBuildProof $native)) -or
        (Get-Json $setup.rust) -cne (Get-Json (Get-RustProfile))) { throw 'Changed native or Rust inputs' }
    $setup
}

function Write-BootstrapSummary($setup) {
    $native = $setup.native
    $state = $native.vcpkg
    Write-Host "Session query succeeded. Source $($setup.source.digest) Rust $($setup.rust.toolchain)"
    Write-Host "Profile $($native.profile) MSVC $($native.compiler) linker $($native.linker) SDK $($native.version) $($state.triplet)"
    Write-Host "vcpkg $($state.revision) tool $($state.hashes['vcpkg.exe']) build records $(Get-TextHash (Get-Json $setup.build))"
    foreach ($name in $state.packages.Keys) {
        $pkg = $state.packages[$name]
        Write-Host "$name $($pkg.arch) $($pkg.version)#$($pkg.revision) $($pkg.features -join ',') ABI $($pkg.abi)"
    }
    foreach ($lib in $NativeLibs) {
        Write-Host "$lib.lib $($state.hashes["installed/x64-windows-static/lib/$lib.lib"])"
    }
    foreach ($step in $setup.steps) { Write-Host "$($step.name) exit=$($step.exit)" }
}

function Assert-ToolingInventory([string[]]$controls) {
    [array]::Sort($controls,[StringComparer]::Ordinal)
    if ($controls.Count -ne 139 -or
        (Get-TextHash ($controls -join '|')) -cne 'FDFD17D086A0271855C06BAF433454AF2A7A38AC9A9E8B4E3E2E0D82FFF9F523') {
        throw 'Unexpected tooling inventory'
    }
}

function Confirm-HostedTooling($setup) {
    $tooling = Import-Attempt (Get-OnlyAttempt tooling) tooling
    Assert-Source $setup.source $tooling.source
    Assert-Source $setup.source (Get-Source)
    Assert-ToolingInventory $tooling.controls
    Write-Host 'Tooling exit=0 controls=139 Desktop NOT RUN'
}

function Confirm-HostedCore($setup) {
    $core = Import-Core (Get-OnlyAttempt core) $setup
    Write-Host "Core profile $($core.native.profile) native SHA256=$($core.nativeDigest)"
    foreach ($step in $core.steps) { Write-Host "$($step.name) exit=$($step.exit)" }
    Write-Host "Debug $($core.tests.debug.passed) release $($core.tests.release.passed) source $($core.source.digest)"
    Write-Host "Core exit=0 executable SHA256=$($core.artifact.sha256) bytes=$($core.artifact.size) Desktop NOT RUN"
}
