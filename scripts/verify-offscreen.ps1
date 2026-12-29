#requires -Version 7.6
[CmdletBinding()]
param([Parameter(Mandatory)][string]$CoreId)
. "$PSScriptRoot/lib/common.ps1"
. "$PSScriptRoot/lib/toolchain.ps1"
. "$PSScriptRoot/lib/core.ps1"
. "$PSScriptRoot/lib/captures.ps1"
. "$PSScriptRoot/lib/offscreen.ps1"

$null=Invoke-Attempt offscreen 'Fixed synthetic render comparison and process samples' {
    $core=Import-Core $CoreId
    if ($core.source.dirty) { throw 'BLOCKED clean committed Core required' }
    $run.source=$core.source
    $run.coreId=$CoreId
    $run.coreSeal=Get-Sha "$Artifacts/$CoreId/receipt.json"
    $run.core='PASS'
    $run.environment='OFFSCREEN/SYNTHETIC'
    $run.input='No presentation, desktop input, clipboard, client or worker dispatch'
    $run.os=[Environment]::OSVersion.VersionString
    $run.processors=[Environment]::ProcessorCount
    $run.visualReview='Required separately'
    $exe="$Artifacts/$CoreId/candidate/f1t-rust.exe"
    $run.binary=$core.artifact.sha256
    $held=[IO.File]::OpenRead($exe)
    try {
        Assert-Binary $core.artifact $exe
        Invoke-OffscreenMatrix $core $exe
        Assert-CoreLink $core $run.coreSeal
    } finally { $held.Dispose() }
}
