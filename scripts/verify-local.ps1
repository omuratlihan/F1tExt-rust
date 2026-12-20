#requires -Version 7.6
[CmdletBinding()]
param(
    [ValidateSet('Core','Desktop','All')][string]$Suite='Core',
    [string]$CoreId,
    [switch]$HostedCore,
    [switch]$DesktopReserved,
    [ValidateNotNullOrWhiteSpace()][string]$Reason='local verification'
)
. "$PSScriptRoot/lib/common.ps1"
. "$PSScriptRoot/lib/toolchain.ps1"
. "$PSScriptRoot/lib/core.ps1"

if ($Suite -ne 'Desktop' -and $CoreId) { throw 'Use -CoreId only with Desktop' }
$bootstrap = $null
if ($HostedCore) {
    if ($Suite -cne 'Core') { throw 'Hosted verification requires Core only' }
    # A separate pwsh process must authenticate the dispatch and the sealed
    # bootstrap again. Neither the switch nor a runner marker selects a pair.
    . "$PSScriptRoot/../tools/ci/hosted.ps1"
    $bootstrap = Enter-HostedGate
    Confirm-HostedTooling $bootstrap
}
if ($Suite -ne 'Desktop') {
    $CoreId = Invoke-Attempt core $Reason { $run.requested = $Suite; Invoke-Core $bootstrap }
}
if ($Suite -ne 'Core') {
    $null = Invoke-Attempt desktop $Reason {
        $run.requested = $Suite
        $run.coreId = $CoreId
        $core = Import-Core $CoreId
        $run.core = 'PASS'
        . "$PSScriptRoot/lib/desktop.ps1"
        Invoke-Desktop $core $DesktopReserved
    }
}
