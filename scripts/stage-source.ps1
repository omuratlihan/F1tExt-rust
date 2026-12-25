#requires -Version 7.6
# Private staging for review. Only the checked toolchain resolves packages
# offline. This command does not build or run an application from the archive.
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
    if ($core.source.dirty -or (Get-Json (Get-RustProfile)) -cne (Get-Json $core.rust)) {
        throw 'Source staging requires a clean Core and its original toolchain'
    }
    $log="$Artifacts/$CoreId/evidence/build/stdout.log"
    $lockHash=$core.source.inputs['Cargo.lock']
    $built=@(Get-CompiledCrates $log $lockHash $core.evidence['build/stdout.log'])
    $tmp=New-OwnedDirectory "$dir/tmp"
    $output=New-OwnedDirectory "$dir/target"
    $logs=New-OwnedDirectory "$ev/metadata"
    $settings=Get-BuildEnvironment $core.rust $core.native $output
    $settings+=@{APPDATA=$tmp; LOCALAPPDATA=$tmp; TEMP=$tmp; TMP=$tmp}
    $options=@('metadata','--locked','--offline','--format-version','1','--filter-platform',$core.target)
    Invoke-CommandStep metadata "$($core.rust.bin)\cargo.exe" $options $logs -Environment $settings -Seconds 120
    $metadata=Read-JsonFile "$logs/stdout.log"
    $crates=@(Get-SourceCrates $metadata (Get-LockedChecksums $lockHash) $built)
    $run.compiled=$built.Count
    $run.resolutionOnly=@($crates | Where-Object { !$_.compiled } | ForEach-Object { "$($_.name)@$($_.version)" })
    $files=Get-StagedSources $core $crates
    $entries=[ordered]@{}
    foreach ($key in $files.Keys) {
        $entries[$key]=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($files[$key]))
    }
    $run.crates=@($files.Keys -clike 'crates/*').Count
    $run.nativeSources=@($files.Keys -clike 'vcpkg/downloads/*').Count
    $run.portFiles=@($files.Keys -clike 'vcpkg/ports/*').Count
    $manifest=[ordered]@{
        status='PRIVATE INPUT REVIEW ONLY. No distribution clearance.'
        scope='Project build inputs, instructions, resolved Windows packages, native ports and sources, Rust library source.'
        target=$core.target; compiledCrates=$run.compiled; resolutionOnly=$run.resolutionOnly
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
    if ((Get-Json (Get-RustProfile)) -cne (Get-Json $core.rust)) { throw 'Staging toolchain changed' }
    if ((Get-Sha $path) -cne $run.archive) { throw 'Source archive changed' }
    [IO.File]::WriteAllText("$path.sha256",$run.archive)
    Write-Host "Private source staging only. $($files.Count) entries. SHA256=$($run.archive)"
}
