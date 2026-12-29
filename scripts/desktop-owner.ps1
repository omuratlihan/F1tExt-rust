#requires -Version 7.6
# Independent, attended coordinator. The verifier must never invoke this file.
[CmdletBinding()]
param([ValidateRange(1,2147483647)][int]$VerifierPid)
. "$PSScriptRoot/lib/common.ps1"
. "$PSScriptRoot/lib/lease.ps1"

if ($env:CODEX_THREAD_ID -or $env:CI -or $Host.Name -cne 'ConsoleHost' -or
    ![Environment]::UserInteractive -or [Console]::IsInputRedirected -or [Console]::IsOutputRedirected) {
    throw 'Use a separate interactive PowerShell terminal as the desktop owner.'
}
Add-Type -AssemblyName System.Drawing
Add-Type -Path "$PSScriptRoot/lib/Window.cs"
$session=[Diagnostics.Process]::GetCurrentProcess().SessionId
$directory=Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'AI-Desktop-Test-Coordinator'
$path="$directory/reservation.json"
$marker="$directory/lease.json"

function Assert-FreeCoordinator {
    if (Test-Path -LiteralPath $directory) { Assert-PlainPath $directory }
    if ((Test-Path -LiteralPath $marker) -or (Test-Path -LiteralPath $path)) {
        throw 'A reservation or lease exists. Leave it in place for independent review.'
    }
    if (![DesktopState]::Interactive()) { throw 'No interactive desktop.' }
    Assert-NoDesktopCompetitor
}

Assert-FreeCoordinator
$window=[DesktopState]::GetForegroundWindow()
[uint32]$ownerId=0
if (!$window -or ![FixtureWindow]::GetWindowThreadProcessId($window,[ref]$ownerId)) {
    throw 'Cannot identify the foreground terminal.'
}
$terminal=[Diagnostics.Process]::GetProcessById($ownerId)
try {
    if ($terminal.SessionId -ne $session -or $terminal.ProcessName -notin 'WindowsTerminal','WindowsTerminalPreview','conhost') {
        throw 'Use Windows Terminal or a dedicated console in this session.'
    }
} finally { $terminal.Dispose() }

if ($VerifierPid) {
    # Keep the handle open across the human challenge and the entire lease.
    $verifier=[Diagnostics.Process]::GetProcessById($VerifierPid)
    $null=$verifier.SafeHandle
    if ($VerifierPid -eq $PID -or $verifier.HasExited -or $verifier.SessionId -ne $session -or
        $verifier.MainModule.FileName -ine [Environment]::ProcessPath) {
        throw 'Expected an independent PowerShell verifier in this session.'
    }
    Write-Host "The named F1tExt verifier (PID $VerifierPid) may activate its own fixtures during this reservation."
}
Write-Host 'Only the human desktop coordinator may reserve this session.'
Write-Host 'Confirm all users and agents have agreed to pause interactive work, including Stockfish Overlay.'
Write-Host 'Check the desktop is clear, with the pointer parked at the far right. Keep this terminal open.'
Write-Host 'Allow up to 30 minutes. After confirmation, do not use input until the run finishes.'
Write-Host 'Input or closing this terminal withdraws the reservation. This helper never launches tests.'
$challenge="EXCLUSIVE $(Get-Random -Minimum 100000 -Maximum 1000000)"
$before=[DesktopState]::LastInput()
$answer=Read-Host "If all conditions hold, type $challenge"
# Read-Host can finish on keydown. Let the operator release Enter before
# measuring the uninterrupted quiet interval and binding the input stamp.
Start-Sleep -Milliseconds 300
$stamp=[DesktopState]::LastInput()
$age=([Environment]::TickCount64 -band 0xffffffffL) - $stamp
if ($answer -cne $challenge -or !$stamp -or $stamp -eq $before -or $age -lt 0 -or $age -gt 3000) {
    throw 'No fresh operator confirmation.'
}
Assert-DesktopForeground $window $ownerId
Write-Host 'Waiting 11 seconds for a quiet desktop.'
Start-Sleep -Seconds 11
Assert-FreeCoordinator
Assert-DesktopForeground $window $ownerId
if ([DesktopState]::LastInput() -ne $stamp -or ![DesktopState]::Quiet($stamp,[Environment]::TickCount64)) {
    throw 'User input changed or could not be verified.'
}

$start=[DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
$record=[ordered]@{
    schema='desktop-reservation/1'; machine=[Environment]::MachineName; session=[long]$session
    project='F1tExt'; environment='HOST NATIVE'; exclusive=$true; cooperating=$true
    foregroundPid=[long]$ownerId; foregroundHwnd=$window.ToInt64(); inputStamp=[long]$stamp
    start=$start; expires=$start+1800
}
Assert-ReservationRecord $record $session $start
$null=[IO.Directory]::CreateDirectory($directory)
Assert-FreeCoordinator
$stream=[IO.FileStream]::new($path,[IO.FileMode]::CreateNew,[IO.FileAccess]::ReadWrite,
    [IO.FileShare]::Read,4096,[IO.FileOptions]::DeleteOnClose)
try {
    if (Test-Path -LiteralPath $marker) { throw 'A lease appeared during confirmation.' }
    Assert-ReservedStart $record $window ([DesktopState]::LastInput())
    $stream.Write($Utf8.GetBytes((Get-Json $record)))
    $stream.Flush($true)
    Write-Host 'One host session reserved. Waiting for the independent verifier to take its lease.'
    $started=$false
    while ([DateTimeOffset]::UtcNow.ToUnixTimeSeconds() -lt $record.expires) {
        if ([DesktopState]::LastInput() -ne $stamp -or ![DesktopState]::Interactive()) {
            throw 'Desktop input or access changed. Reservation withdrawn.'
        }
        if (Test-Path -LiteralPath $marker) {
            if ($VerifierPid -and !$started) {
                # The verifier opens the lease before flushing its short JSON record.
                Assert-PlainPath $marker
                $probe=[IO.File]::Open($marker,'Open','Read',([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
                try { $empty=($probe.Length -eq 0) } finally { $probe.Dispose() }
                if ($empty) {
                    Assert-DesktopForeground $window $ownerId
                    Start-Sleep -Milliseconds 25
                    continue
                }
                $bytes=Read-ReservationBytes $marker
                $candidate=ConvertFrom-Json -AsHashtable -NoEnumerate -InputObject ($Utf8.GetString($bytes))
                Assert-NoDesktopCompetitor
                Assert-VerifierLease $candidate $record $VerifierPid ([DateTimeOffset]::UtcNow.ToUnixTimeSeconds())
                Assert-ReservedStart $record $window ([DesktopState]::LastInput())
                if (![FixtureWindow]::PermitVerifier($verifier)) {
                    throw 'Windows declined foreground delegation. The reservation is withdrawn.'
                }
                Write-Host "Windows accepted the handoff to verifier PID $VerifierPid."
            }
            $started=$true
        }
        elseif ($started) { break }
        else { Assert-DesktopForeground $window $ownerId }
        Start-Sleep -Milliseconds 250
    }
} finally {
    $stream.Dispose()
    if ($VerifierPid) { $verifier.Dispose() }
    Write-Host 'Reservation closed. Check verifier results before resuming desktop work.'
}
