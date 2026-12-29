#requires -Version 7.6
[CmdletBinding()]
param([Parameter(Mandatory)][string]$CoreId)
. "$PSScriptRoot/lib/common.ps1"
. "$PSScriptRoot/lib/toolchain.ps1"
. "$PSScriptRoot/lib/core.ps1"
. "$PSScriptRoot/lib/captures.ps1"
. "$PSScriptRoot/lib/bundle.ps1"

# A rehearsal cannot be imported as a package, Desktop or artifact receipt.
# The ordinary package path still requires full Desktop and image review.
$null=Invoke-Attempt rehearsal 'Private offline distribution test' {
    $core=Import-Core $CoreId
    $run.coreId=$core.id
    $run.core='PASS'
    $run.coreSeal=Get-Sha "$Artifacts/$CoreId/receipt.json"
    $run.source=$core.source
    $run.environment='OFFSCREEN/SYNTHETIC'
    $run.binary=$core.artifact.sha256
    $archive="$ev/PRIVATE-OFFLINE-REHEARSAL.zip"
    $files=Get-RehearsalFiles $core
    Write-Candidate $archive $files
    $run.archive=Get-Sha $archive
    [IO.File]::WriteAllText("$archive.sha256",$run.archive)
    $run.inventory=Get-TextHash ($Utf8.GetString($files['inventory.json']))
    $index=ConvertFrom-Json -InputObject $Utf8.GetString($files['components.json']) -AsHashtable
    $run.crates=$index.crates.Count
    $run.nativePackages=$index.native.Count

    # Recreate expected bytes from the sealed inputs, independently of ZIP metadata.
    Assert-CurrentCore $core
    $expected=Get-RehearsalFiles $core
    $repeat="$dir/repeated.zip"
    Write-Candidate $repeat $expected
    $run.repeat=Get-Sha $repeat
    if ($run.repeat -cne $run.archive) { throw 'Non-reproducible archive' }
    $destination="$ev/extracted"
    Expand-CheckedCandidate $archive $run.archive $expected $destination
    $exe="$destination/f1t-rust.exe"
    $held=[IO.File]::OpenRead($exe)
    try {
        Assert-Binary $core.artifact $exe
        Assert-ProductVersion ([Diagnostics.FileVersionInfo]::GetVersionInfo($exe)) $core.artifact.version
        $root=New-OwnedDirectory "$ev/version"
        $child=New-FixtureEnvironment $root
        Invoke-CommandStep version $exe @('--version') $root -Cwd $root -Environment $child -Seconds 10
        if ([IO.File]::ReadAllText("$root/stdout.log").Trim() -cne "F1tExt $($core.artifact.version)" -or
            (Get-Item -LiteralPath "$root/stderr.log").Length) { throw 'Extracted version mismatch' }
        foreach ($folder in $child.APPDATA,$child.LOCALAPPDATA) {
            if (@(Get-ChildItem -LiteralPath $folder -Force).Count) { throw 'Version query touched local data' }
        }
        $run.version=$core.artifact.version
        $run.smoke=[ordered]@{}
        foreach ($backend in 'dx','gl') {
            $root=New-OwnedDirectory "$ev/$backend"
            $child=New-FixtureEnvironment $root
            $options=@('--capture-layout','frame.ppm','--no-font-cache')
            $renderer='Direct3D 11'
            if ($backend -ceq 'gl') { $options+='--opengl'; $renderer='OpenGL' }
            Assert-Payload $expected $destination
            Assert-Binary $core.artifact $exe
            Invoke-CommandStep $backend $exe $options $root -Cwd $root -Environment $child -Seconds 45
            $run.smoke[$backend]=Assert-Capture $root $renderer 'built'
            if ($run.smoke[$backend] -cne $StatsReference) { throw "Changed $backend Stats output" }
        }
        Assert-Payload $expected $destination
        Assert-CoreLink $core $run.coreSeal
        if ([IO.File]::ReadAllText("$archive.sha256") -cne $run.archive -or (Get-Sha $archive) -cne $run.archive) {
            throw 'Inputs or archive changed during smoke test'
        }
    } finally { $held.Dispose() }
    Write-Host "Private rehearsal only. ZIP SHA256=$($run.archive) EXE SHA256=$($run.binary)"
}
