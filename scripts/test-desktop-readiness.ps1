#requires -Version 7.6
# Read-only, advisory preflight. Never reserve a desktop, acquire a lease,
# start a fixture or generate any input from this command.
[CmdletBinding()]
param()
. "$PSScriptRoot/lib/common.ps1"
. "$PSScriptRoot/lib/lease.ps1"

$directory = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'AI-Desktop-Test-Coordinator'
try {
    $snapshot = Read-DesktopReservation $directory
    $reservationPath = $snapshot.path
    $reservationSeal = $snapshot.seal
    if (Test-Path -LiteralPath "$directory/lease.json") { throw 'BLOCKED occupied or interrupted desktop lease' }
    Add-Type -AssemblyName System.Drawing
    Add-Type -Path "$PSScriptRoot/lib/Window.cs"
    if (![Environment]::UserInteractive -or ![DesktopState]::Interactive()) { throw 'BLOCKED no input desktop' }
    $window = [DesktopState]::GetForegroundWindow()
    $inputStamp = [DesktopState]::LastInput()
    if (![DesktopState]::Quiet($inputStamp,[Environment]::TickCount64)) { throw 'BLOCKED recent or ambiguous desktop input' }
    Assert-NoDesktopCompetitor
    Assert-ReservationCurrent
    Assert-ReservationRecord $snapshot.record ([Diagnostics.Process]::GetCurrentProcess().SessionId) ([DateTimeOffset]::UtcNow.ToUnixTimeSeconds())
    Assert-DesktopForeground $window $snapshot.record.foregroundPid
    if ([DesktopState]::LastInput() -ne $inputStamp) { throw 'BLOCKED unexpected desktop input' }
    Write-Host "$($snapshot.record.environment) reservation observed. No lease acquired. Desktop NOT RUN."
} catch {
    $reason = 'BLOCKED desktop readiness could not be verified'
    if ($_.Exception.Message -cmatch '^BLOCKED [A-Za-z ]+$') { $reason=$_.Exception.Message }
    [Console]::Error.WriteLine("$reason. Desktop NOT RUN.")
    exit 2
}
