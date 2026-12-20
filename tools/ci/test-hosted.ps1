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
    $event = @{
        GITHUB_EVENT_NAME='workflow_dispatch'; GITHUB_REPOSITORY='omuratlihan/F1tExt-rust'
        GITHUB_REF='refs/heads/ci/f1text-hosted-core'; GITHUB_RUN_ATTEMPT='1'; GITHUB_RUN_ID='123'
        GITHUB_WORKFLOW_REF='omuratlihan/F1tExt-rust/.github/workflows/windows-core.yml@refs/heads/ci/f1text-hosted-core'
        GITHUB_SHA=$run.source.head; GITHUB_WORKFLOW_SHA=$run.source.head; APPROVED_SHA=$run.source.head
    }
    foreach ($key in $event.Keys) { [Environment]::SetEnvironmentVariable($key,$event[$key]) }
    $source = @{head=$run.source.head; dirty=$false}
    Confirm-Case 'consistent dispatch' { Get-Dispatch $source }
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

function Test-Prerequisites {
    $roots = @("$ev/Program Files/VS/Enterprise","$ev/Program Files (x86)/VS/BuildTools")
    Confirm-Case 'no candidate' { Resolve-Toolset $roots } 'Need one VS'
    foreach ($base in $roots) {
        $vc = New-OwnedDirectory "$base/VC/Tools/MSVC/14.52.37025/bin/Hostx64/x64"
        [IO.File]::WriteAllText("$vc/cl.exe",'stub')
        Confirm-Case "deduplicate $([IO.Path]::GetFileName($base)) toolset" { Resolve-Toolset @($base,$base.ToUpperInvariant()) }
    }
    Confirm-Case 'ambiguous installations' { Resolve-Toolset $roots } 'Need one VS'
    $windows = Get-WindowsProfile
    foreach ($key in 'compiler','linker','version') {
        $wrong = ConvertFrom-Json -AsHashtable -InputObject (Get-Json $windows)
        $wrong[$key] = '0.0'
        Confirm-Case "wrong $key" { Assert-WindowsProfile $wrong } 'Unqualified'
        $wrong[$key] = $null
        Confirm-Case "missing $key" { Assert-WindowsProfile $wrong } 'Unqualified'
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
    Confirm-Case 'wrong first linker' { Assert-VcpkgEnvironment (@('C:\other\link.exe')+$envLines) $windows } 'search order'
    foreach ($var in 'INCLUDE','LIB') {
        $shadowed = $envLines -replace "^$var=","$var=C:\other\VC\Tools\MSVC\14.51\include;"
        Confirm-Case "shadowed $var" { Assert-VcpkgEnvironment $shadowed $windows } 'Competing vcpkg search root'
    }
    Confirm-Case 'duplicate tooling names' { Assert-ToolingInventory (@('interference') * 36) } 'Unexpected tooling inventory'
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
    Test-Dispatch
    Test-Prerequisites
    Test-FailurePaths
    Assert-Source $run.source (Get-Source)
    Write-Host "$($run.controls.Count) CI controls"
}
