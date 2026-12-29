#requires -Version 7.6
[CmdletBinding()]
param([Parameter(Mandatory)][string]$DesktopId,[switch]$ReviewedImages)
. "$PSScriptRoot/lib/common.ps1"
. "$PSScriptRoot/lib/toolchain.ps1"
. "$PSScriptRoot/lib/core.ps1"
. "$PSScriptRoot/lib/desktop.ps1"
. "$PSScriptRoot/lib/bundle.ps1"

$null=Invoke-Attempt package 'Build private local candidate from verified bytes' {
    $pair=Import-Desktop $DesktopId
    Set-Qualification $pair
    if (!$ReviewedImages) { throw 'BLOCKED review the Desktop captures before passing -ReviewedImages' }
    $run.visualReview='Operator confirmed review of Desktop captures'
    $files=Get-Payload $pair
    $archive="$ev/local-candidate.zip"
    Write-Candidate $archive $files
    $run.archive=Get-Sha $archive
    [IO.File]::WriteAllText("$archive.sha256",$run.archive)
    $run.inventory=Get-TextHash ($Utf8.GetString($files['inventory.json']))
    Assert-CoreLink $pair.core $run.coreSeal
    Write-Host "$archive SHA256=$($run.archive)"
}
