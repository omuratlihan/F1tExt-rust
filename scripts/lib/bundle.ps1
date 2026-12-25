. "$PSScriptRoot/notices.ps1"

# Reconstruct exactly the permitted flat payload from local qualification, including the
# canonical inventory bytes. No entry name or destination is chosen by the archive.
function Get-Payload($pair) {
    $core = $pair.core
    $desktop = $pair.desktop
    $native = $core.native
    $vcpkg = $native.vcpkg
    $provenance = [ordered]@{
        schema='f1text.candidate/1'; classification='LOCAL CANDIDATE'
        package='f1t-rust'; version=$core.artifact.version; target=$core.target
        commit=$core.source.head; dirty=$core.source.dirty; inputDigest=$core.source.digest
        lock=$core.source.inputs['Cargo.lock']; executable=$core.artifact.sha256
        core=$core.id; desktop=$desktop.id; gates=$desktop.gates
        tests=$core.tests; hosted='DEFERRED'; publicRelease='UNQUALIFIED'
        rustc=($core.rust.rustc -split '\r?\n')[0]; cargo=($core.rust.cargo -split '\r?\n')[0]
        tools=$core.rust.hashes; msvc=$native.compiler; linker=$native.linker; sdk=$native.version
        nativeDigest=$core.nativeDigest; crt=$core.artifact.flags; libraries=$core.artifact.libraries
        vcpkgCheckout=$vcpkg.revision; vcpkgDirty=$vcpkg.dirty; triplet=$vcpkg.triplet
        packages=$vcpkg.packages; origin=$vcpkg.packageOrigin
    }
    $instructions = @'
LOCAL CANDIDATE for Windows x64. Private local verification only.
This is an unsigned build. No hosted, live League, capture or release qualification.
Use scripts/verify-artifact.ps1 from the matching checkout to validate this archive
and run its isolated offline Stats capture. Do not start the program with no arguments.
Windows fonts and system graphics components are external prerequisites.
See provenance.json for build identity and inventory.json for the payload hashes.
See LICENSE for GPLv3 terms and warranty exclusions. See imgui-LICENSE.txt,
THIRD-PARTY-NOTICES.txt and RUST-LIBRARY-COPYRIGHT.html for third-party credits.
The accompanying license files do not constitute a redistribution clearance.
'@
    New-DistributionFiles $core $provenance $instructions
}

function Get-RehearsalFiles($core) {
    if ($core.source.dirty -or $core.core -cne 'PASS' -or $core.desktop -cne 'NOT RUN' -or $core.fullLocal) {
        throw 'Private rehearsal requires a clean Core receipt'
    }
    $provenance=[ordered]@{
        schema='f1text.rehearsal/1'; classification='PRIVATE OFFLINE REHEARSAL ONLY'
        commit=$core.source.head; inputDigest=$core.source.digest; lock=$core.source.inputs['Cargo.lock']
        target=$core.target; version=$core.artifact.version; executable=$core.artifact.sha256
        rustc=($core.rust.rustc -split '\r?\n')[0]; nativeDigest=$core.nativeDigest
        msvc=$core.native.compiler; linker=$core.native.linker; sdk=$core.native.version
        core=$core.id; tests=$core.tests; desktop='NOT RUN'; liveClient='NOT RUN'
        hosted='REQUIRES SEPARATE EVIDENCE'; publicRelease='UNQUALIFIED'
    }
    $instructions=@'
PRIVATE OFFLINE REHEARSAL ONLY. Windows x64. Unsigned. Do not distribute.
Desktop interaction, live compatibility and capture behavior are unqualified.
Do not start this executable with no arguments or connect it to a real account.
Use scripts/test-distribution.ps1 with the original Core receipt in its matching
checkout to rebuild, extract and smoke-test the archive with synthetic data.
Windows fonts and graphics components are external prerequisites.
See provenance.json and inventory.json for source identity and payload hashes.
See LICENSE for GPLv3 terms and warranty exclusions. See components.json,
imgui-LICENSE.txt, THIRD-PARTY-NOTICES.txt and RUST-LIBRARY-COPYRIGHT.html
for the dependency inventory and notices.
Licensing and the corresponding source distribution require release review.
'@
    New-DistributionFiles $core $provenance $instructions
}

function New-DistributionFiles($core,$provenance,[string]$instructions) {
    $exe = "$Artifacts/$($core.id)/candidate/f1t-rust.exe"
    Assert-Binary $core.artifact $exe
    $instructions += [char]10 + 'F1tExt is based in part on the work of the FreeType Team (https://freetype.org/).'
    $files = [ordered]@{
        'f1t-rust.exe'=[IO.File]::ReadAllBytes($exe)
        'LICENSE'=[IO.File]::ReadAllBytes("$Repo/LICENSE")
        'imgui-LICENSE.txt'=[IO.File]::ReadAllBytes("$Repo/native/imgui/LICENSE.txt")
        'READ-ME.txt'=$Utf8.GetBytes($instructions.Replace([string][char]13,[string]::Empty)+[char]10)
        'provenance.json'=$Utf8.GetBytes((Get-Json $provenance))
    }
    $dependencies=Get-ComponentFiles $core
    foreach ($key in $dependencies.Keys) { $files.Add($key,$dependencies[$key]) }
    $inventory = [ordered]@{}
    foreach ($key in $files.Keys) {
        $inventory[$key]=[ordered]@{size=$files[$key].Length; sha256=[Convert]::ToHexString(
            [Security.Cryptography.SHA256]::HashData($files[$key]))}
    }
    if ($inventory['f1t-rust.exe'].sha256 -cne $core.artifact.sha256) { throw 'Executable changed during packaging' }
    if ($inventory.LICENSE.sha256 -cne $core.source.inputs.LICENSE -or
        $inventory['imgui-LICENSE.txt'].sha256 -cne $core.source.inputs['native/imgui/LICENSE.txt']) {
        throw 'License changed during packaging'
    }
    $files['inventory.json']=$Utf8.GetBytes((Get-Json $inventory))
    $files
}

function Get-JsonStrings($value) {
    if ($value -is [string]) { $value }
    elseif ($value -is [Collections.IDictionary]) {
        foreach ($key in $value.psbase.Keys) {
            $key
            Get-JsonStrings $value[$key]
        }
    } elseif ($value -is [array]) {
        foreach ($item in $value) { Get-JsonStrings $item }
    }
}

function Assert-DistributionEntry([string]$name,[byte[]]$bytes) {
    Assert-DistributionBytes $bytes
    if ($name.EndsWith('.json',[StringComparison]::OrdinalIgnoreCase)) {
        # Scan keys and decoded string values too. JSON escapes path separators.
        $data=ConvertFrom-Json -InputObject $Utf8.GetString($bytes) -AsHashtable -DateKind String -NoEnumerate
        $strings=@(Get-JsonStrings $data)
        if ($strings.Count) { Assert-DistributionBytes $Utf8.GetBytes(($strings -join [char]10)) }
    }
}

function Write-Candidate([string]$path,$files) {
    foreach ($key in $files.Keys) { Assert-DistributionEntry $key $files[$key] }
    $stream = [IO.File]::Open($path,'CreateNew','Write','None')
    try {
        $archive = [IO.Compression.ZipArchive]::new($stream,'Create')
        try {
            foreach ($key in $files.Keys) {
                $entry=$archive.CreateEntry($key)
                # Equal inputs on the same runtime must reproduce the ZIP.
                $entry.LastWriteTime=[DateTimeOffset]::new(2000,1,1,0,0,0,[TimeSpan]::Zero)
                $entry.ExternalAttributes=32
                $output=$entry.Open()
                try { $output.Write($files[$key],0,$files[$key].Length) } finally { $output.Dispose() }
            }
        } finally { $archive.Dispose() }
    } finally { $stream.Dispose() }
}

function Assert-Payload($files,[string]$root) {
    Assert-PlainPath $root
    $entries=@(Get-ChildItem -LiteralPath $root -Force)
    if ($entries.Count -ne $files.Count) { throw 'Extracted count mismatch' }
    foreach ($entry in $entries) {
        Assert-PlainPath $entry.FullName
        if ($entry.PSIsContainer -or $entry.Name -cnotin $files.Keys -or $entry.Length -ne $files[$entry.Name].Length -or
            ![Linq.Enumerable]::SequenceEqual[byte]([IO.File]::ReadAllBytes($entry.FullName),$files[$entry.Name])) {
            throw 'Extracted content mismatch'
        }
        Assert-DistributionEntry $entry.Name $files[$entry.Name]
    }
}

function Expand-CheckedCandidate([string]$path,[string]$digest,$files,[string]$destination) {
    Assert-PlainPath $path
    $stream=[IO.File]::OpenRead($path)
    try {
        if ((Get-Sha $path) -cne $digest) { throw 'Archive hash mismatch' }
        $archive=[IO.Compression.ZipArchive]::new($stream,'Read')
        try {
            $seen=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
            if ($archive.Entries.Count -ne $files.Count) { throw 'Unexpected archive count' }
            foreach ($entry in $archive.Entries) {
                $key=$entry.FullName
                if ($key -cnotmatch '^[A-Za-z0-9][A-Za-z0-9._-]*$' -or $key -cnotin $files.Keys -or
                    !$seen.Add($key) -or $entry.ExternalAttributes -ne 32 -or $entry.Length -ne $files[$key].Length) {
                    throw 'Unsafe, duplicate or unexpected archive entry'
                }
                # Bound decompression to the independently known length, even on malformed ZIPs.
                $inputStream=$entry.Open()
                try {
                    $bytes=[byte[]]::new($entry.Length)
                    $inputStream.ReadExactly($bytes,0,$bytes.Length)
                    if ($inputStream.ReadByte() -ne -1 -or ![Linq.Enumerable]::SequenceEqual[byte]($bytes,$files[$key])) {
                        throw 'Inventory or content mismatch'
                    }
                } finally { $inputStream.Dispose() }
            }
            # Only after all paths, sizes, metadata and bytes (including inventory) agree.
            $owned=New-OwnedDirectory $destination
            foreach ($entry in $archive.Entries) {
                [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,"$owned/$($entry.FullName)",$false)
            }
        } finally { $archive.Dispose() }
    } finally { $stream.Dispose() }
    Assert-Payload $files $owned
}

function Set-Qualification($pair) {
    $run.coreId=$pair.core.id
    $run.desktopId=$pair.desktop.id
    $run.coreSeal=$pair.desktop.coreSeal
    $run.desktopSeal=Get-Sha "$Artifacts/$($run.desktopId)/receipt.json"
    $run.sourceDigest=$pair.core.source.digest
    $run.sha256=$pair.core.artifact.sha256
    $run.core='PASS'
    $run.desktop='PASS'
}
