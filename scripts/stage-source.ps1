#requires -Version 7.6
# Private staging for review. No downloads, installs, source extraction or execution.
[CmdletBinding()]
param([Parameter(Mandatory)][string]$CoreId)
. "$PSScriptRoot/lib/common.ps1"
. "$PSScriptRoot/lib/toolchain.ps1"
. "$PSScriptRoot/lib/core.ps1"
. "$PSScriptRoot/lib/bundle.ps1"
. "$PSScriptRoot/lib/source.ps1"

$null=Invoke-Attempt source 'Private build inputs for corresponding source review' {
    $core=Import-Core $CoreId
    $run.coreId=$core.id
    $run.core='PASS'
    $run.coreSeal=Get-Sha "$Artifacts/$CoreId/receipt.json"
    $run.source=$core.source
    $run.binary=$core.artifact.sha256
    $files=Get-StagedSources $core
    $entries=[ordered]@{}
    foreach ($key in $files.Keys) {
        $entries[$key]=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($files[$key]))
    }
    $run.crates=@($files.Keys -clike 'crates/*').Count
    $run.nativeSources=@($files.Keys -clike 'vcpkg/downloads/*').Count
    $run.portFiles=@($files.Keys -clike 'vcpkg/ports/*').Count
    $manifest=[ordered]@{
        status='PRIVATE INPUT REVIEW ONLY. No distribution clearance.'
        scope='Project build inputs, selected instructions, compiled Cargo packages, native ports and sources, Rust library source.'
        limits='Requires external build tools, SDK, registry metadata and vcpkg. Native producer verification requires separate build evidence.'
        commit=$core.source.head; inputDigest=$core.source.digest; executable=$run.binary
        vcpkgCheckout=$core.native.vcpkg.revision; packages=$core.native.vcpkg.packages; sha256=$entries
    }
    $files.Add('STAGING.json',$Utf8.GetBytes((Get-Json $manifest)))
    $path="$ev/PRIVATE-SOURCE-REVIEW.zip"
    Write-StagedSources $path $files
    $run.archive=Get-Sha $path
    Assert-StagedSources $path $files
    Assert-CoreLink $core $run.coreSeal
    if ((Get-Sha $path) -cne $run.archive) { throw 'Source archive changed' }
    [IO.File]::WriteAllText("$path.sha256",$run.archive)
    Write-Host "Private source staging only. $($files.Count) entries. SHA256=$($run.archive)"
}
