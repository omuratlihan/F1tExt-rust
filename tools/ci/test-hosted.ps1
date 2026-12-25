#requires -Version 7.6
# Local boundary checks. Use a separate PowerShell process for the synthetic event.
[CmdletBinding()]
param()
. "$PSScriptRoot/bootstrap.ps1"

function Confirm-Case([string]$name,[scriptblock]$check,[string]$expected='') {
    $failure = $null
    try { & $check | Out-Null } catch { $failure = $_ }
    if ($failure -and (!$expected -or $failure.Exception.Message -notmatch $expected)) { throw $failure }
    if ($expected -and !$failure) { throw "Unexpected acceptance $name" }
    $run.controls.Add($name)
    Write-Host "PASS $name"
}

function Test-Dispatch {
    # Use the verified public candidate author's identity, without logging it.
    $author = Read-Tool git.exe @('show','-s','--no-notes','--format=%ae','HEAD')
    if ($author -cnotmatch '^([1-9][0-9]*)\+([\w-]+)@users\.noreply\.github\.com$') { throw 'Expected a noreply base' }
    $env:GITHUB_ACTOR = $Matches[2]
    $env:GITHUB_TRIGGERING_ACTOR = $env:GITHUB_ACTOR
    $env:GITHUB_ACTOR_ID = $Matches[1]
    $env:RUNNER_OS = 'Windows'
    $env:RUNNER_ENVIRONMENT = 'github-hosted'
    $env:RUNNER_ARCH = 'X64'
    $env:RUNNER_TEMP = $ev
    $env:ImageOS = 'local-simulation'
    $env:ImageVersion = 'fixture'
    $env:F1TEXT_WINDOWS_PROFILE = 'hosted-windows-2025'
    $event = @{
        GITHUB_EVENT_NAME='workflow_dispatch'; GITHUB_REPOSITORY='omuratlihan/F1tExt-rust'
        GITHUB_REF='refs/heads/ci/f1text-hosted-core'; GITHUB_RUN_ATTEMPT='1'; GITHUB_RUN_ID='123'
        GITHUB_WORKFLOW_REF='omuratlihan/F1tExt-rust/.github/workflows/windows-core.yml@refs/heads/ci/f1text-hosted-core'
        GITHUB_SHA=$run.source.head; GITHUB_WORKFLOW_SHA=$run.source.head; APPROVED_SHA=$run.source.head
    }
    foreach ($key in $event.Keys) { [Environment]::SetEnvironmentVariable($key,$event[$key]) }
    $source = @{head=$run.source.head; dirty=$false}
    Confirm-Case 'consistent dispatch' { Get-Dispatch $source }
    $env:RUNNER_ARCH = 'ARM64'
    Confirm-Case 'reject hosted ARM64' { Get-Dispatch $source } 'Unqualified runner'
    $env:RUNNER_ARCH = 'X64'
    $env:RUNNER_ENVIRONMENT = 'self-hosted'
    Confirm-Case 'reject self-hosted' { Get-Dispatch $source } 'Unqualified runner'
    $env:RUNNER_ENVIRONMENT = 'github-hosted'
    foreach ($value in 'local','other','') {
        $env:F1TEXT_WINDOWS_PROFILE = $value
        Confirm-Case "dispatch refuses profile '$value'" { Get-Dispatch $source } 'Invalid Windows profile'
    }
    $env:F1TEXT_WINDOWS_PROFILE = 'hosted-windows-2025'
    Confirm-Case 'hosted gate required even for valid dispatch' { Get-CoreProfile $null } 'Missing hosted Core gate'
    foreach ($key in 'GITHUB_ACTOR','GITHUB_TRIGGERING_ACTOR','GITHUB_ACTOR_ID') {
        $old = [Environment]::GetEnvironmentVariable($key)
        [Environment]::SetEnvironmentVariable($key,'other')
        Confirm-Case "reject $key" { Get-Dispatch $source } 'Unexpected dispatch operator'
        [Environment]::SetEnvironmentVariable($key,$old)
    }
    $old = $env:GITHUB_ACTOR_ID
    $env:GITHUB_ACTOR_ID = $old + '0'
    Confirm-Case 'reject different operator account' { Get-Dispatch $source } 'Unexpected dispatch operator'
    $env:GITHUB_ACTOR_ID = $old
    foreach ($key in $event.Keys) {
        [Environment]::SetEnvironmentVariable($key,'invalid')
        Confirm-Case "reject $key" { Get-Dispatch $source } 'Unapproved dispatch'
        [Environment]::SetEnvironmentVariable($key,$event[$key])
    }
    $variants = @{empty=''; mismatch=('f'*40); newline=($run.source.head+"`n")}
    foreach ($variant in $variants.Keys) {
        $value = $variants[$variant]
        $env:APPROVED_SHA = $value
        Confirm-Case "SHA $variant" { Get-Dispatch $source } 'Unapproved dispatch'
    }
    $env:APPROVED_SHA = $event.APPROVED_SHA
    Confirm-Case 'changed checkout' { Get-Dispatch @{head=('0'*40);dirty=$false} } 'Unapproved dispatch'
    Confirm-Case 'dirty checkout' { Get-Dispatch @{head=$source.head;dirty=$true} } 'Unapproved dispatch'
    foreach ($file in '.github/workflows/windows-core.yml','tools/ci/bootstrap.ps1','tools/ci/hosted.ps1','Cargo.lock') {
        $changed = ConvertFrom-Json -AsHashtable -InputObject (Get-Json $run.source)
        if (!$changed.inputs[$file]) { throw "Missing input $file" }
        $changed.inputs[$file] = 'changed'
        Confirm-Case "changed $file" { Assert-Source $run.source $changed } 'build inputs changed'
    }
}

function Test-ProfileSelection {
    Confirm-Case 'local Core default' {
        if ((Get-CoreProfile $null) -cne 'local') { throw 'Unexpected default' }
    }
    $env:GITHUB_ACTIONS = 'true'
    Confirm-Case 'runner marker cannot select a profile' { Get-Dispatch $run.source } 'Unqualified runner'
    Confirm-Case 'runner marker cannot use local Core' { Get-CoreProfile $null } 'Missing hosted Core gate'
    Confirm-Case 'missing profile' { Get-WindowsProfile } 'Invalid Windows profile'
    Confirm-Case 'unknown profile' { Get-WindowsPolicy 'auto' } 'Invalid Windows profile'
    Confirm-Case 'empty profile' { Get-WindowsPolicy '' } 'Invalid Windows profile'
    Confirm-Case 'malformed profile' { Get-WindowsPolicy "local`n" } 'Invalid Windows profile'
    Confirm-Case 'array profile' { Get-WindowsPolicy @('local') } 'Invalid Windows profile'
}

# Read the actual installations and SDK. Only the two FileVersion observations
# are substituted in this scope. No hosted or native build is claimed.
function Test-ObservedPair($local) {
    $dispatch = Get-Dispatch @{head=$run.source.head;dirty=$false}
    $policyId = $dispatch.profile
    $versions = @{'cl.exe'='19.52.37032.0';'link.exe'='14.52.37032.0'}
    $readVersion = (Get-Command Get-X64Version).ScriptBlock
    function Get-X64Version($file) {
        $leaf = [IO.Path]::GetFileName($file)
        $actual = & $readVersion $file
        if ($versions.ContainsKey($leaf)) { return $versions[$leaf] }
        $actual
    }
    Confirm-Case 'local exact observed pair' {
        if ($local.compiler -cne '19.52.37029.0' -or $local.linker -cne '14.52.37029.0') { throw 'Local pair changed' }
    }
    Confirm-Case 'reproduce S1 mismatch under local pins' { Get-WindowsProfile local } 'Unqualified compiler'
    $hosted = Get-WindowsProfile $policyId
    Confirm-Case 'run 2 observed pair in simulated hosted context' {
        if ($hosted.profile -cne 'hosted-windows-2025' -or $hosted.compiler -cne $versions['cl.exe'] -or
            $hosted.linker -cne $versions['link.exe'] -or !$hosted.hashes['rc.exe']) { throw 'Hosted profile lost' }
    }
    $versions['cl.exe'] = $local.compiler
    Confirm-Case 'local compiler with hosted linker' { Get-WindowsProfile $policyId } 'Unqualified compiler'
    $versions['link.exe'] = $local.linker
    Confirm-Case 'hosted rejects local pair' { Get-WindowsProfile $policyId } 'Unqualified compiler'
    $versions['cl.exe'] = $hosted.compiler
    Confirm-Case 'hosted compiler with local linker' { Get-WindowsProfile $policyId } 'Unqualified compiler'
    $versions['link.exe'] = '14.52.37033.0'
    Confirm-Case 'unreviewed servicing revision' { Get-WindowsProfile $policyId } 'Unqualified compiler'
    $versions['link.exe'] = $hosted.linker
    $versions['rc.exe'] = '10.0.22621.1'
    Confirm-Case 'resource compiler from wrong SDK' { Get-WindowsProfile $policyId } 'Incompatible SDK'
    $versions.Remove('rc.exe')
    $wrong = ConvertFrom-Json -AsHashtable -InputObject (Get-Json $hosted)
    $wrong.bin = "$ev\other\Hostx64\x64"
    Confirm-Case 'right versions wrong compiler path' { Assert-WindowsProfile $wrong $policyId $local.tools } 'Wrong Windows tool'
    $source = $run.source
    $setup = @{dispatch=$dispatch;native=$hosted;rust=@{fixture=1};source=$source;id='bootstrap-fixture'}
    $record = @{native=(ConvertFrom-Json -AsHashtable -InputObject (Get-Json $hosted));rust=$setup.rust;source=$source;bootstrapId=$setup.id}
    Confirm-Case 'matched bootstrap and Core profile evidence' { Assert-CoreInputs $record $setup }
    $record.native.hashes['cl.exe'] = 'different'
    Confirm-Case 'altered compiler identity before Core' { Assert-CoreInputs $record $setup } 'different dependencies'
    $record.native = $hosted
    $record.bootstrapId = 'other'
    Confirm-Case 'different bootstrap attempt' { Assert-CoreInputs $record $setup } 'different dependencies'
    $record.bootstrapId = $setup.id
    $record.native = $local
    Confirm-Case 'reject local native record in hosted Core' { Assert-CoreInputs $record $setup } 'Core profile mismatch'
    $dispatch.profile = 'local'
    Confirm-Case 'reject local bootstrap profile under hosted dispatch' { Get-CoreProfile $setup } 'Invalid Windows profile'
    $readHash = (Get-Command Get-Sha).ScriptBlock
    function Get-Sha($file) {
        if ($file.EndsWith('/um/Windows.h')) { throw 'missing SDK header' }
        & $readHash $file
    }
    Confirm-Case 'incomplete SDK blocks qualification' { Get-WindowsProfile $policyId } 'missing SDK header'
}

function Test-NativeCommands($windows) {
    $bin = $windows.bin
    $kit = "$($windows.sdk)\bin\$($windows.version)\x64"
    $cache = @(
        "CMAKE_C_COMPILER:FILEPATH=$bin\cl.exe","CMAKE_AR:FILEPATH=$bin\lib.exe"
        "CMAKE_LINKER:FILEPATH=$bin\link.exe","CMAKE_RC_COMPILER:FILEPATH=$kit\rc.exe"
    ).Replace('\','/')
    $trace = @("`"$bin\cl.exe`" /MT /c a.c","`"$bin\lib.exe`" /out:a.lib","`"$bin\link.exe`" /out:a.exe")
    $trace += "cmcldeps.exe RC `"$($bin.Replace('\','/'))/cl.exe`" `"$kit\rc.exe`""
    Confirm-Case 'native cache and static commands' { Assert-NativeCommands $windows brotli rel $cache $trace }
    Confirm-Case 'competing cache linker' {
        Assert-NativeCommands $windows brotli rel ($cache + 'CMAKE_LINKER:FILEPATH=other/link.exe') $trace
    } 'Unexpected LINKER'
    Confirm-Case 'additional relative compiler' {
        Assert-NativeCommands $windows brotli rel $cache ($trace + 'cl.exe /MT /c b.c')
    } 'Wrong cl search path'
    Confirm-Case 'additional absolute linker' {
        Assert-NativeCommands $windows brotli rel $cache ($trace + '"C:/other/link.exe" /out:b.exe')
    } 'Wrong link search path'
    Confirm-Case 'foreign resource compiler' {
        Assert-NativeCommands $windows brotli rel $cache ($trace + '"C:/other/rc.exe"')
    } 'Wrong rc search path'
    Confirm-Case 'dynamic CRT' { Assert-NativeCommands $windows brotli rel $cache ($trace -replace '/MT','/MD') } 'Wrong compiler or CRT'
}

function Test-Prerequisites {
    $policy = Get-WindowsPolicy local
    $roots = @("$ev/Program Files/VS/Enterprise","$ev/Program Files (x86)/VS/BuildTools")
    Confirm-Case 'no candidate' { Resolve-Toolset $roots $policy } 'Need one VS'
    foreach ($base in $roots) {
        $vc = New-OwnedDirectory "$base/VC/Tools/MSVC/14.52.37025/bin/Hostx64/x64"
        [IO.File]::WriteAllText("$vc/cl.exe",'stub')
        Confirm-Case "deduplicate $([IO.Path]::GetFileName($base)) toolset" { Resolve-Toolset @($base,$base.ToUpperInvariant()) $policy }
    }
    Confirm-Case 'ambiguous installations' { Resolve-Toolset $roots $policy } 'Need one VS'
    Confirm-Case 'missing linker binary' { Get-X64Version "$vc/link.exe" } 'GetAttributes'
    Confirm-Case 'wrong binary architecture' { Get-X64Version "$env:SystemRoot\SysWOW64\cmd.exe" } 'Expected x64'
    $windows = Get-WindowsProfile local
    Test-NativeCommands $windows
    Test-ObservedPair $windows
    foreach ($key in 'compiler','linker','version') {
        $wrong = ConvertFrom-Json -AsHashtable -InputObject (Get-Json $windows)
        $wrong[$key] = '0.0'
        Confirm-Case "wrong $key" { Assert-WindowsProfile $wrong local $windows.tools } 'Unqualified'
        $wrong[$key] = $null
        Confirm-Case "missing $key" { Assert-WindowsProfile $wrong local $windows.tools } 'Unqualified'
    }
    $vc = $windows.tools
    $sdk = $windows.sdk
    $ver = $windows.version
    $envLines = @(
        "INCLUDE=$vc\include;$sdk\Include\$ver\ucrt;$sdk\Include\$ver\shared;$sdk\Include\$ver\um"
        "LIB=$vc\lib\x64;$sdk\Lib\$ver\ucrt\x64;$sdk\Lib\$ver\um\x64"
        "WindowsSDKVersion=$ver\","VCToolsInstallDir=$vc\"
        "$($windows.bin)\cl.exe","$($windows.bin)\link.exe","$sdk\bin\$ver\x64\rc.exe"
    )
    Confirm-Case 'correct vcpkg search paths' { Assert-VcpkgEnvironment $envLines $windows }
    Confirm-Case 'wrong SDK library' {
        Assert-VcpkgEnvironment ($envLines -replace '26100\.0\\um\\x64','99999.0\um\x64') $windows
    } 'Wrong vcpkg LIB'
    Confirm-Case 'wrong LIB architecture under approved root' {
        Assert-VcpkgEnvironment ($envLines -replace '^LIB=',"LIB=$vc\lib\x86;") $windows
    } 'LIB architecture'
    Confirm-Case 'wrong first compiler' { Assert-VcpkgEnvironment (@('C:\other\cl.exe')+$envLines) $windows } 'search order'
    Confirm-Case 'wrong first resource compiler' { Assert-VcpkgEnvironment (@('C:\other\rc.exe')+$envLines) $windows } 'search order'
    Confirm-Case 'wrong first linker' { Assert-VcpkgEnvironment (@('C:\other\link.exe')+$envLines) $windows } 'search order'
    foreach ($var in 'INCLUDE','LIB') {
        $shadowed = $envLines -replace "^$var=","$var=C:\other\VC\Tools\MSVC\14.51\include;"
        Confirm-Case "shadowed $var" { Assert-VcpkgEnvironment $shadowed $windows } 'Competing vcpkg search root'
    }
    Confirm-Case 'duplicate tooling names' { Assert-ToolingInventory (@('interference') * 128) } 'Unexpected tooling inventory'
    $root = New-OwnedDirectory "$ev/native"
    Confirm-Case 'empty native root' { Assert-EmptyNativeTree $root }
    foreach ($item in 'installed','packages','buildtrees') {
        $candidate = New-OwnedDirectory "$root/$item"
        $subdir = New-OwnedDirectory "$candidate/$item"
        [IO.File]::WriteAllText("$subdir/stale",'old')
        Confirm-Case "reuse of $item" { Assert-EmptyNativeTree $candidate } 'already populated'
    }
    $state = Get-VcpkgProfile
    Confirm-Case 'reference packages' { Assert-PackageGraph $state }
    $state.triplet = 'x64-windows'
    Confirm-Case 'dynamic triplet' { Assert-PackageGraph $state } 'Unexpected native inputs'
    $state.triplet = 'x64-windows-static'
    $state.packages.bzip2.revision = 0
    Confirm-Case 'wrong port revision' { Assert-PackageGraph $state } 'Unexpected package bzip2'
    $state.packages.Remove('brotli')
    Confirm-Case 'missing package' { Assert-PackageGraph $state } 'Unexpected native inputs'
    Confirm-Case 'valid session DWORD' { Assert-SessionQuery { [uint32]0 } }
    Confirm-Case 'unavailable session' { Assert-SessionQuery { $null } } 'Missing session'
    Confirm-Case 'failed session' { Assert-SessionQuery { throw 'idle check' } } 'idle check'
}

function Test-FailurePaths {
    $stub = "$ev/stub.ps1"
    [IO.File]::WriteAllText($stub,"Write-Output PASS`nexit 23`n")
    Confirm-Case 'acquisition printed PASS but exited 23' {
        Invoke-Acquisition nonzero "$PSHOME/pwsh.exe" @('-NoProfile','-File',$stub)
    } 'exit 23'
    if ($run.steps[-1].exit -ne 23 -or (Get-Content "$ev/nonzero/stdout.log" -Raw).Trim() -cne 'PASS') {
        throw 'Lost child exit or output'
    }
    $rust = Get-RustProfile
    $empty = New-OwnedDirectory "$ev/empty-cargo"
    $settings = @{CARGO_HOME=$empty;CARGO_NET_OFFLINE='true';RUSTC="$($rust.bin)\rustc.exe";PATH="$($rust.bin);$env:PATH"}
    Confirm-Case 'missing locked offline crates' {
        Invoke-Acquisition missing "$($rust.bin)/cargo.exe" @('metadata','--locked','--offline','--format-version','1',
            '--filter-platform',$Target) 60 $settings
    } 'exit 101'
    if (!(Select-String -LiteralPath "$ev/missing/stderr.log" -SimpleMatch '--offline' -Quiet)) {
        throw 'Missing offline diagnostic'
    }

    # Replace discovery and network boundaries in this scope. Never install anything.
    $trace = [Collections.Generic.List[string]]::new()
    $original = $run
    function Get-Source { @{ head=$original.source.head; dirty=$false } }
    function Get-WindowsProfile { throw 'no compiler' }
    function Invoke-Acquisition([string]$name) { $trace.Add($name); throw 'simulated acquisition failure' }
    $run = @{controls=$original.controls}
    Confirm-Case 'prerequisite stops acquisition' { Invoke-Bootstrap } 'no compiler'
    if ($trace.Count) { throw 'Unexpected acquisition' }
    function Get-WindowsProfile { @{compiler='test';linker='test';version='test'} }
    function New-OwnedDirectory { 'controlled' }
    function Add-Type {}
    function Assert-SessionQuery { throw 'input query failed' }
    Confirm-Case 'session failure stops acquisition' { Invoke-Bootstrap } 'input query failed'
    if ($trace.Count) { throw 'Unexpected acquisition after session failure' }
    function Assert-SessionQuery {}
    Confirm-Case 'acquisition failure stops downstream steps' { Invoke-Bootstrap } 'simulated acquisition failure'
    if (($trace -join ',') -cne 'rust') { throw 'Bootstrap did not stop at first failure' }
}

$null = Invoke-Attempt ci 'Local controlled workflow boundary tests' {
    $run.source = Get-Source
    $run.controls = [Collections.Generic.List[string]]::new()
    Test-ProfileSelection
    Test-Dispatch
    Test-Prerequisites
    Test-FailurePaths
    Assert-Source $run.source (Get-Source)
    Write-Host "$($run.controls.Count) CI controls"
}
