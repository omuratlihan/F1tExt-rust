#requires -Version 7.6
[CmdletBinding()]
param([Parameter(Mandatory)][string]$EvidenceRoot)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repo = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$base = (Get-Item -LiteralPath $EvidenceRoot).FullName
if ([IO.Path]::GetRelativePath($repo,$base) -notmatch '^\.local-artifacts\\phase2d3?-[a-z0-9-]+$') {
    throw 'Use an ignored .local-artifacts/phase2d-* or phase2d3-* directory'
}
$dir = (New-Item -ItemType Directory -Path "$base/probes $([guid]::NewGuid().ToString('N').Substring(0,12))").FullName
$results = [Collections.Generic.List[object]]::new()

# A fixed copy of the reviewed invocation, never code read from YAML.
# Simulate only the already checked repository and the final Git recheck.
$shell = @'
$ErrorActionPreference = 'stop'
function git {
    if ($args[0] -eq 'rev-parse') { $env:APPROVED_SHA }
    elseif ($args[0] -ne 'status') { throw 'Unexpected Git command' }
}
if ($env:PROBE_CASE -eq 'success') { & "$PSHOME/pwsh.exe" -NoProfile -Command 'exit 49' }
try { & ./tools/ci/prepare.ps1 }
catch {
  $reason = 'unexpected launcher exception'
  if ($_.Exception -is [Management.Automation.CommandNotFoundException]) { $reason = 'launcher missing' }
  if ($_.Exception -is [Management.Automation.ParseException]) { $reason = 'launcher syntax error' }
  if ($_.Exception -is [Management.Automation.ParameterBindingException]) { $reason = 'launcher binding failed' }
  Write-Host "::error::setup fail prepare.ps1 $reason"
  exit 1
}
if ($LASTEXITCODE) { exit $LASTEXITCODE }
[IO.File]::WriteAllText("$PWD/downstream",'ready')
if ((Test-Path -LiteralPath variable:\LASTEXITCODE)) { exit $LASTEXITCODE }
'@

# Only temporary copies receive these doubles. Real bootstrap, receipt sealing,
# native pipe/exit handling, gate import and operator-facing output are exercised.
$doubles = @'
function Read-Tool($program,$arguments) {
    if ($arguments[0] -eq 'show') {
        $actor = "$env:GITHUB_ACTOR_ID+$env:GITHUB_ACTOR@users.noreply.github.com"
        return "$actor`n$actor"
    }
    ''
}
function Get-Source { [ordered]@{head=$env:APPROVED_SHA;branch='';dirty=$false;status='';inputs=@{file='test'};digest='test'} }
function Find-VisualStudio { "$Repo/fixture" }
function Get-X64Version($file) {
    $pair = if ($env:PROBE_CASE -eq 'local-pair') { '37029' } else { '37032' }
    if ($file.EndsWith('cl.exe')) { return "19.52.$pair.0" }
    if ($file.EndsWith('link.exe')) { return "14.52.$pair.0" }
    throw 'Unexpected version query'
}
function Get-WindowsProfile($profileId) {
    if ($env:PROBE_CASE -eq 'compiler') { throw 'Unqualified compiler, linker or SDK' }
    $vc = Resolve-Toolset @(Find-VisualStudio) (Get-WindowsPolicy $profileId)
    $bin = "$vc\bin\Hostx64\x64"
    $observed = [ordered]@{
        profile=$profileId; compiler=Get-X64Version "$bin\cl.exe"; linker=Get-X64Version "$bin\link.exe"
        version='10.0.26100.0'; tools=$vc; bin=$bin
        sdk=[Environment]::GetFolderPath('ProgramFilesX86') + '\Windows Kits\10'
    }
    Assert-WindowsProfile $observed $profileId $vc
    $observed
}
function Add-Type {}
function Assert-SessionQuery {
    if ($env:PROBE_CASE -eq 'api') { throw 'idle check' }
    if ($env:PROBE_CASE -eq 'exception') { throw "Authorization: Bearer ProbeCanary123`n::error::fake" }
}
function Get-RustProfile { [ordered]@{toolchain="1.100.1-$Target";bin=$PSHOME} }
function Invoke-WebRequest {}
function Assert-VcpkgCheckout {}
function Assert-VcpkgEnvironment {}
function Get-NativeProfile($profileId) {
    if ($env:PROBE_CASE -eq 'drift' -and (Test-Path -LiteralPath "$Repo/verified")) { return @{test='changed'} }
    [IO.File]::WriteAllText("$Repo/verified",'sampled')
    Get-WindowsProfile $profileId
}
function Get-NativeBuildProof { @{proof=1} }
function Confirm-HostedTooling {}
function Get-BuildEnvironment {
    if ($run.bootstrapId -and $run.native.profile -ceq 'hosted-windows-2025') {
        throw 'controlled stop after hosted profile verification'
    }
    throw 'wrong Core inputs'
}
function New-ChildInfo {
    $info = [Diagnostics.ProcessStartInfo]::new()
    $info.FileName = "$PSHOME/pwsh.exe"
    if ($env:PROBE_CASE -eq 'launch') { $info.FileName = "$Repo/missing-tool.exe" }
    $info.UseShellExecute = $false
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    foreach ($arg in '-NoProfile','-File',"$Repo/native.ps1") { $info.ArgumentList.Add($arg) }
    $info
}
function Write-BootstrapSummary($setup) {
    if ($setup.status -cne 'PASS' -or $setup.steps.Count -ne 8 -or !$setup.emptyTree -or
        !$setup.sessionQuery -or $setup.build.proof -ne 1 -or $setup.dispatch.checkout -cne $env:APPROVED_SHA -or
        $setup.native.profile -cne 'hosted-windows-2025' -or $setup.native.compiler -cne '19.52.37032.0' -or
        $setup.native.linker -cne '14.52.37032.0') {
        throw 'Unexpected receipt shape'
    }
    Write-Host 'receipt verified 8 commands'
}
'@
$native = @'
[IO.File]::AppendAllText("$PWD/launches","child`n")
switch ($env:PROBE_CASE) {
    'silent' { exit 23 }
    'nonzero' {
        Write-Output PASS
        $example = 'https://' + 'user:ProbeCanary123' + '@invalid/'
        [Console]::Error.WriteLine("Could not resolve host: $example`r`n::warning::fake")
        exit 23
    }
    'untrusted' {
        Write-Output "`e[31m##[error]private`n::set-output name=x::ProbeCanary123"
        $example = 'C:' + '\Users\ImaginaryOperator\private'
        [Console]::Error.WriteLine("$example`nAuthorization: Bearer ProbeCanary123")
        exit 23
    }
}
[Console]::Error.WriteLine('harmless stderr')
'@

function Invoke-Probe([string]$name,[int]$expected,[string[]]$required,[int]$launches=0) {
    $root = (New-Item -ItemType Directory -Path "$dir/$name").FullName
    $ci = (New-Item -ItemType Directory -Path "$root/tools/ci").FullName
    $lib = (New-Item -ItemType Directory -Path "$root/scripts/lib").FullName
    $temp = (New-Item -ItemType Directory -Path "$root/temp").FullName
    foreach ($file in 'prepare','bootstrap','diagnostics','hosted') {
        Copy-Item -LiteralPath "$PSScriptRoot/$file.ps1" -Destination $ci
    }
    foreach ($file in 'common','core','toolchain') {
        Copy-Item -LiteralPath "$repo/scripts/lib/$file.ps1" -Destination $lib
    }
    Add-Content -LiteralPath "$ci/hosted.ps1" -Value ("`n"+$doubles)
    [IO.File]::WriteAllText("$root/native.ps1",$native)
    [IO.File]::WriteAllText("$root/runner.ps1",$shell)
    if ($name -ne 'compiler') {
        $bin = (New-Item -ItemType Directory -Path "$root/fixture/VC/Tools/MSVC/14.52.37025/bin/Hostx64/x64").FullName
        foreach ($tool in 'cl','link') { [IO.File]::WriteAllText("$bin/$tool.exe",'fixture') }
    }
    $child = "$ci/bootstrap.ps1"
    $summary = "$temp/summary.md"
    switch ($name) {
        'launcher' { [IO.File]::WriteAllText("$ci/prepare.ps1","throw 'ProbeCanary123'") }
        'reporter' { [IO.File]::WriteAllText("$ci/diagnostics.ps1","throw 'ProbeCanary123'") }
        'log' { $null = New-Item -ItemType Directory -Path "$temp/bootstrap.log" }
        'helper' { [IO.File]::WriteAllText("$ci/hosted.ps1","throw 'cannot find path ImaginaryOperator'") }
        'binding' { [IO.File]::WriteAllText($child,'param([int]$DiagnosticTag)') }
        'empty' { [IO.File]::WriteAllText($child,'exit 23') }
        'summary' { [IO.File]::WriteAllText($child,'exit 23'); $summary = $temp }
        'missing' {
            # Simulate a disappearing log by inspecting an absent path after close.
            Add-Content -LiteralPath "$ci/diagnostics.ps1" -Value '$inspectLog = (Get-Command Get-SetupLogState).ScriptBlock'
            Add-Content -LiteralPath "$ci/diagnostics.ps1" -Value 'function Get-SetupLogState($path) { & $inspectLog "$path.absent" }'
            [IO.File]::WriteAllText($child,'exit 23')
        }
        { $_ -in 'direct','file' } { [IO.File]::WriteAllText($child,'Write-Output PASS; exit 23') }
        'incomplete' { [IO.File]::WriteAllText($child,'Write-Output PASS; exit 0') }
        'paths' { Add-Content -LiteralPath "$ci/hosted.ps1" -Value "`nfunction Set-HostedPaths { throw 'Unexpected acquisition override' }" }
        'collision' { $null = New-Item -ItemType Directory -Path "$temp/f1t-vcpkg" }
    }
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = "$PSHOME/pwsh.exe"
    $start.WorkingDirectory = $root
    $start.UseShellExecute = $false
    $start.RedirectStandardOutput = $true
    $start.RedirectStandardError = $true
    $cmd = if ($name -eq 'file') { '-NoProfile','-File',"$root/runner.ps1" } else { '-NoProfile','-Command',". './runner.ps1'" }
    foreach ($arg in $cmd) { $start.ArgumentList.Add($arg) }
    $sha = 'a' * 40
    $vars = @{
        GITHUB_ACTIONS='true'; RUNNER_OS='Windows'; RUNNER_ENVIRONMENT='github-hosted'; RUNNER_ARCH='X64'
        ImageOS='test'; ImageVersion='test'; RUNNER_TEMP=$temp; GITHUB_STEP_SUMMARY=$summary; PROBE_CASE=$name
        GITHUB_EVENT_NAME='workflow_dispatch'; GITHUB_REPOSITORY='omuratlihan/F1tExt-rust'
        GITHUB_REF='refs/heads/ci/f1text-hosted-core'; GITHUB_RUN_ATTEMPT='1'; GITHUB_RUN_ID='123'
        GITHUB_WORKFLOW_REF='omuratlihan/F1tExt-rust/.github/workflows/windows-core.yml@refs/heads/ci/f1text-hosted-core'
        GITHUB_SHA=$sha; GITHUB_WORKFLOW_SHA=$sha; APPROVED_SHA=$sha
        GITHUB_ACTOR='fixture'; GITHUB_TRIGGERING_ACTOR='fixture'; GITHUB_ACTOR_ID='123'
        F1TEXT_WINDOWS_PROFILE='hosted-windows-2025'
    }
    if ($name -eq 'bad-profile') { $vars.F1TEXT_WINDOWS_PROFILE = "ProbeCanary123`n::warning::fake" }
    foreach ($key in $vars.Keys) { $start.Environment[$key] = $vars[$key] }
    $proc = [Diagnostics.Process]::Start($start)
    try {
        $stdout = $proc.StandardOutput.ReadToEndAsync()
        $stderr = $proc.StandardError.ReadToEndAsync()
        if (!$proc.WaitForExit(75000)) { $proc.Kill($true); throw "$name timeout" }
        $code = $proc.ExitCode
        $console = $stdout.Result + $stderr.Result
    } finally { $proc.Dispose() }
    [IO.File]::WriteAllText("$root/console.txt",$console)
    $note = if (Test-Path -LiteralPath $summary -PathType Leaf) { [IO.File]::ReadAllText($summary) }
    if ("$console$note" -match 'ProbeCanary|ImaginaryOperator|Authorization|::warning|::set-output|##\[|https?://|\x1B|[a-z]:[\\/]') {
        throw "Unsafe output $name"
    }
    $actual = if (Test-Path -LiteralPath "$root/launches") { [IO.File]::ReadAllLines("$root/launches").Length } else { 0 }
    if ($expected -ne $code -or $actual -ne $launches -or
        (Test-Path -LiteralPath "$root/downstream") -ne ($expected -eq 0)) {
        throw "Unexpected result $name exit=$code launches=$actual"
    }
    foreach ($pattern in $required) {
        if ($console -cnotmatch $pattern) { throw "$name missing $pattern" }
    }
    if ($name -in 'launch','helper','paths','exception','collision','api' -and $console -match 'child-exit=') {
        throw "Invented native status $name"
    }
    $annotations = [regex]::Matches($console,'(?m)^::error::(.*)$')
    if ($annotations.Count -ne [int]($expected -ne 0)) { throw "$name annotation count" }
    if ($expected -and $name -notin 'summary','launcher' -and (!$note -or $note.Trim() -cne $annotations[0].Groups[1].Value.Trim())) {
        throw "$name inconsistent summary"
    }
    if ($name -eq 'success') {
        # Exercise the production child entry and the real sealed bootstrap
        # import. The disposable fixture stops before the first Cargo command.
        Copy-Item -LiteralPath "$repo/scripts/verify-local.ps1" -Destination "$root/scripts"
        $start.ArgumentList.Clear()
        foreach ($arg in '-NoProfile','-File','scripts/verify-local.ps1','-Suite','Core','-HostedCore') {
            $start.ArgumentList.Add($arg)
        }
        $childCore = [Diagnostics.Process]::Start($start)
        try {
            $out = $childCore.StandardOutput.ReadToEndAsync()
            $err = $childCore.StandardError.ReadToEndAsync()
            if (!$childCore.WaitForExit(30000)) { $childCore.Kill($true); throw 'Core probe timeout' }
            $report = $out.Result + $err.Result
            [IO.File]::WriteAllText("$root/core.txt",$report)
            if ($childCore.ExitCode -ne 1 -or $report -cnotmatch 'controlled stop after hosted profile verification' -or
                [IO.File]::ReadAllLines("$root/launches").Length -ne 8) { throw 'Unexpected Core child result' }
        } finally { $childCore.Dispose() }
    }
    $results.Add(@{name=$name;exit=$code;launches=$actual})
    Write-Host "PASS $name exit=$code children=$actual"
}

Invoke-Probe launcher 1 @('fail prepare.ps1','unexpected launcher exception')
Invoke-Probe reporter 1 @('fail reporter','log=not-created')
Invoke-Probe log 1 @('fail bootstrap.log','log=not-created')
Invoke-Probe binding 1 @('fail bootstrap.ps1','PowerShell parameter binding failed')
Invoke-Probe helper 1 @('fail import.hosted','required command or file missing','tools/ci/hosted.ps1 line=')
Invoke-Probe paths 1 @('fail hosted.paths','disallowed build environment override')
Invoke-Probe bad-profile 1 @('fail dispatch','missing or wrong hosted Windows profile')
Invoke-Probe local-pair 1 @('fail msvc.sdk','profile=hosted-windows-2025 expected MSVC 14.52.37025',
    'cl 19.52.37032.0 link 14.52.37032.0','observed-cl=19.52.37029.0 observed-link=14.52.37029.0','prepare-exit=1')
Invoke-Probe compiler 1 @('fail msvc.sdk','expected MSVC','matching-directories=0')
Invoke-Probe api 1 @('fail session.query','GetLastInputInfo returned failure')
Invoke-Probe exception 1 @('fail session.query RuntimeException','tools/ci/hosted.ps1 line=')
Invoke-Probe collision 1 @('ok session.query','fail vcpkg.directory','task directory already exists')
# The dot-sourced GitHub wrapper under -Command reports 1 for exit 23.
# Its own log preserves both the child and the invoked script exit.
Invoke-Probe empty 1 @('exit=23 log=empty','no recognized child diagnostic')
Invoke-Probe summary 1 @('prepare-exit=23','step summary unavailable')
Invoke-Probe missing 1 @('exit=23 log=missing','prepare-exit=23')
Invoke-Probe direct 1 @('exit=23 log=written','prepare-exit=23')
Invoke-Probe file 23 @('exit=23 log=written','prepare-exit=23')
Invoke-Probe incomplete 1 @('exit=0','incomplete bootstrap record')
Invoke-Probe launch 1 @('fail rustup.install','Win32=2','no process result')
Invoke-Probe silent 1 @('fail rustup.install','child-exit=23','no recognized tool diagnostic') 1
Invoke-Probe nonzero 1 @('child-exit=23','stderr matched DNS resolution failed','bootstrap.ps1 exit=1') 1
Invoke-Probe untrusted 1 @('fail rustup.install','child-exit=23','no recognized tool diagnostic') 1
Invoke-Probe drift 1 @('ok receipt','exit=0 log=written','fail receipt.verify','changed native or Rust inputs') 8
Invoke-Probe success 0 @('ok msvc.sdk cl=19.52.37032.0 link=14.52.37032.0 SDK=10.0.26100.0','ok receipt','exit=0 log=written','receipt verified 8 commands','ok summary') 8
$results | ConvertTo-Json | Set-Content -LiteralPath "$dir/results.json"
Write-Host "$($results.Count) diagnostic probes passed"
