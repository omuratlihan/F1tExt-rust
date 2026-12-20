# Called with & by the Actions shell, only after checkout and operator verification.
# Keep the child process isolated. Do not load project helpers to launch it.
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $false
$stage = 'reporter'
$logState = 'not-created'
$childExit = $null
$failure = ''
$lastHint = ''
$finished = $false
$logWriter = $null
$wrapperExit = 1

Write-Host 'setup start reporter'
try {
    . "$PSScriptRoot/diagnostics.ps1"
    Write-Host 'setup ok reporter'
    $stage = 'bootstrap.log'
    Write-Host "setup start $stage"
    $logPath = Join-Path $env:RUNNER_TEMP 'bootstrap.log'
    $logWriter = [IO.StreamWriter]::new([IO.File]::Open($logPath,'CreateNew','Write','Read'))
    Write-Host "setup ok $stage"
    $logState = 'open'
    $stage = 'bootstrap.ps1'
    Write-Host "setup start $stage"

    # Per-process framing separates trusted progress from arbitrary stdout/stderr.
    # Tool output and arguments never become progress or workflow commands.
    $tag = [guid]::NewGuid().ToString('N') + ' '
    & "$PSHOME/pwsh.exe" -NoProfile -File tools/ci/bootstrap.ps1 -DiagnosticTag $tag 2>&1 | ForEach-Object {
        $line = $_.ToString()
        if ($logState -eq 'open') {
            try { $logWriter.WriteLine($line) } catch { $logState = 'incomplete' }
        }
        if ($line.StartsWith($tag,[StringComparison]::Ordinal)) {
            $record = $line.Substring($tag.Length).TrimEnd()
            if ($record -cmatch '\A(start|ok|fail) ([a-z0-9.-]{1,48})( [a-zA-Z0-9 ./=_+#-]{1,384})?\z') {
                Write-Host "setup $record"
                $stage = $Matches[2]
                if ($Matches[1] -eq 'fail' -and !$failure) { $failure = $record }
                if ($record -ceq 'ok receipt') { $finished = $true }
            }
        } elseif (!$lastHint) {
            $lastHint = Get-SetupHint $line
        }
    }
    $childExit = $LASTEXITCODE
    try { $logWriter.Dispose() } catch { $logState = 'incomplete' }
    $logWriter = $null
    if ($logState -eq 'open') {
        try { $logState = Get-SetupLogState $logPath } catch { $logState = 'unreadable' }
    }
    Write-Host "setup pwsh bootstrap.ps1 exit=$childExit log=$logState"
    if ($childExit -ne 0) {
        $wrapperExit = $childExit
        if (!$failure) {
            if (!$lastHint) { $lastHint = 'no recognized child diagnostic' }
            $failure = "fail $stage pwsh exit=$childExit $lastHint"
        }
    } elseif (!$finished -or $failure -or $logState -ne 'written') {
        if (!$failure) { $failure = "fail $stage incomplete bootstrap record or log" }
    } else {
        # Recheck before loading scripts from the checkout again.
        $stage = 'git.recheck'
        Write-Host "setup start $stage"
        $head = git rev-parse --verify HEAD 2>> $logPath
        if ($LASTEXITCODE) { $wrapperExit = $LASTEXITCODE; throw 'git rev-parse' }
        $changes = git status --porcelain --untracked-files=all 2>> $logPath
        if ($LASTEXITCODE) { $wrapperExit = $LASTEXITCODE; throw 'git status' }
        if ($changes -or $head -cne $env:APPROVED_SHA) { throw 'Source or build inputs changed' }
        Write-Host "setup ok $stage"
        $stage = 'receipt.verify'
        Write-Host "setup start $stage"
        . "$PSScriptRoot/hosted.ps1"
        $setup = Enter-HostedGate
        Write-Host "setup ok $stage"
        $stage = 'summary'
        Write-Host "setup start $stage"
        Write-BootstrapSummary $setup
        Write-Host "setup ok $stage"
        $wrapperExit = 0
    }
} catch {
    if (!$failure) {
        $failure = "fail $stage could not load tools/ci/diagnostics.ps1"
        try { $failure = "fail $stage $(Get-SetupProblem $_)" } catch {}
    }
} finally {
    if ($logWriter) { try { $logWriter.Dispose() } catch { $logState = 'incomplete' } }
}
if ($wrapperExit -ne 0) {
    $message = "setup $failure log=$logState prepare-exit=$wrapperExit"
    if ($message -cnotmatch '\A[a-zA-Z0-9 ./=_+#-]{1,550}\z') { $message = "setup fail $stage unsafe detail withheld" }
    Write-Host "::error::$message"
    try { Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Value $message }
    catch { Write-Host 'setup warning step summary unavailable' }
}
exit $wrapperExit
