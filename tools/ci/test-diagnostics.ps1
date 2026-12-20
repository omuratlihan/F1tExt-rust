#requires -Version 7.6
[CmdletBinding()]
param([Parameter(Mandatory)][string]$EvidenceRoot)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$repo = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$base = (Get-Item -LiteralPath $EvidenceRoot).FullName
if ([IO.Path]::GetRelativePath($repo,$base) -notmatch '^\.local-artifacts\\phase2d-[a-z0-9-]+$') {
    throw 'Use an ignored .local-artifacts/phase2d-* directory'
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
function Read-Tool { '' }
function Get-Source { [ordered]@{head='test';branch='';dirty=$false;status='';inputs=@{file='test'};digest='test'} }
function Get-Dispatch($source) { @{checkout=$source.head} }
function Get-WindowsProfile {
    if ($env:PROBE_CASE -eq 'compiler') { throw 'Unqualified compiler, linker or SDK' }
    [ordered]@{compiler='19.52.37029.0';linker='14.52.37029.0';version='10.0.26100.0';tools="$Repo/tool"}
}
function Find-VisualStudio {}
function Add-Type {}
function Assert-SessionQuery {
    if ($env:PROBE_CASE -eq 'api') { throw 'idle check' }
    if ($env:PROBE_CASE -eq 'exception') { throw "Authorization: Bearer ProbeCanary123`n::error::fake" }
}
function Get-RustProfile { [ordered]@{toolchain="1.100.1-$Target";bin=$PSHOME} }
function Invoke-WebRequest {}
function Assert-VcpkgCheckout {}
function Assert-VcpkgEnvironment {}
function Get-NativeProfile {
    if ($env:PROBE_CASE -eq 'drift' -and (Test-Path -LiteralPath "$Repo/verified")) { return @{test='changed'} }
    [IO.File]::WriteAllText("$Repo/verified",'sampled')
    @{test='isolated'}
}
function Get-NativeBuildProof { @{proof=1} }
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
        !$setup.sessionQuery -or $setup.build.proof -ne 1 -or $setup.dispatch.checkout -ne 'test') {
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
    $vars = @{RUNNER_ENVIRONMENT='github-hosted';RUNNER_ARCH='X64';ImageOS='test';ImageVersion='test'
        RUNNER_TEMP=$temp;GITHUB_STEP_SUMMARY=$summary;APPROVED_SHA='test';PROBE_CASE=$name}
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
    $results.Add(@{name=$name;exit=$code;launches=$actual})
    Write-Host "PASS $name exit=$code children=$actual"
}

Invoke-Probe launcher 1 @('fail prepare.ps1','unexpected launcher exception')
Invoke-Probe reporter 1 @('fail reporter','log=not-created')
Invoke-Probe log 1 @('fail bootstrap.log','log=not-created')
Invoke-Probe binding 1 @('fail bootstrap.ps1','PowerShell parameter binding failed')
Invoke-Probe helper 1 @('fail import.hosted','required command or file missing','tools/ci/hosted.ps1 line=')
Invoke-Probe paths 1 @('fail hosted.paths','disallowed build environment override')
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
Invoke-Probe success 0 @('ok receipt','exit=0 log=written','receipt verified 8 commands','ok summary') 8
$results | ConvertTo-Json | Set-Content -LiteralPath "$dir/results.json"
Write-Host "$($results.Count) diagnostic probes passed"
