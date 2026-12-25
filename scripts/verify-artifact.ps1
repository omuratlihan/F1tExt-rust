#requires -Version 7.6
[CmdletBinding()]
param([Parameter(Mandatory)][string]$PackageId)
. "$PSScriptRoot/lib/common.ps1"
. "$PSScriptRoot/lib/toolchain.ps1"
. "$PSScriptRoot/lib/core.ps1"
. "$PSScriptRoot/lib/desktop.ps1"
. "$PSScriptRoot/lib/bundle.ps1"

$null=Invoke-Attempt artifact 'Independent extraction and synthetic startup' {
    $run.packageId=$PackageId
    $run.environment='OFFSCREEN/SYNTHETIC'
    $package=Import-Attempt $PackageId package
    $pair=Import-Desktop $package.desktopId
    Set-Qualification $pair
    foreach ($key in 'coreId','desktopId','coreSeal','desktopSeal','sourceDigest','sha256','core','desktop') {
        if ($package[$key] -cne $run[$key]) { throw "Package mismatch $key" }
    }
    $archive="$Artifacts/$PackageId/evidence/local-candidate.zip"
    $files=Get-Payload $pair
    if (!$package.fullLocal -or !$package.visualReview -or
        [IO.File]::ReadAllText("$archive.sha256") -cne $package.archive -or
        $package.inventory -cne (Get-TextHash ($Utf8.GetString($files['inventory.json'])))) { throw 'Invalid package receipt' }
    $run.archive=$package.archive
    $destination="$ev/extracted"
    Expand-CheckedCandidate $archive $run.archive $files $destination
    $binary="$destination/f1t-rust.exe"
    $root=New-OwnedDirectory "$ev/smoke"
    $child=New-FixtureEnvironment $root
    $lock=[IO.File]::OpenRead($binary)
    try {
        Assert-Binary $pair.core.artifact $binary
        Assert-Payload $files $destination
        Invoke-CommandStep smoke $binary @('--capture-layout','frame.ppm','--no-font-cache') $root -Cwd $root -Environment $child -Seconds 45
        $run.smoke=Assert-Capture $root 'Direct3D 11' 'built'
        if ($run.smoke -cne $StatsReference) { throw 'Changed Stats output' }
        Assert-Payload $files $destination
        Assert-CoreLink $pair.core $run.coreSeal
    } finally { $lock.Dispose() }
}
