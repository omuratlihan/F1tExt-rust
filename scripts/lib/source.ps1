# Private build-input archive. Byte verification here is separate from the
# flat, executable package policy. Never extract an upstream archive to disk.
function Assert-StageName([string]$name) {
    foreach ($part in $name.Split('/')) {
        if ($part -cnotmatch '^[A-Za-z0-9_.+-]+\z' -or $part.EndsWith('.') -or
            $part -match '^(?:con|prn|aux|nul|com\d|lpt\d)(?:\.|$)' -or
            $part -in '.git','.local-artifacts','target') { throw 'Unsafe source name' }
    }
}

function Read-SourceBytes([string]$path,[string]$expected) {
    Assert-PlainPath $path
    $bytes=[IO.File]::ReadAllBytes($path)
    $digest=switch ($expected.Length) {
        64 { [Security.Cryptography.SHA256]::HashData($bytes) }
        128 { [Security.Cryptography.SHA512]::HashData($bytes) }
        default { throw 'Missing source checksum' }
    }
    if ([Convert]::ToHexString([byte[]]$digest) -cne $expected.ToUpperInvariant()) { throw 'Source checksum mismatch' }
    ,$bytes
}

function Read-SourceText([string]$root,[string]$revision,[string]$name) {
    Assert-StageName $name
    if ($revision -cnotmatch '^[0-9a-f]{40}\z') { throw 'Expected a full source revision' }
    # Source documents and notices come from the selected Git blob. Never
    # substitute a later local edit, smudge filter or checkout newline policy.
    $text=Read-Tool git.exe @('--no-replace-objects','-C',$root,'cat-file','blob',"${revision}:$name") -KeepLineEndings
    if ([string]::IsNullOrWhiteSpace($text)) { throw 'Empty source document' }
    ,$Utf8.GetBytes($text)
}

function Add-NativeSources($files,$native) {
    $root=$native.root
    if ($native.dirty -or (Read-Tool git.exe @('-C',$root,'rev-parse','HEAD')) -cne $native.revision) {
        throw 'Unverified vcpkg source checkout'
    }
    $archives=@{
        freetype='freetype-freetype-VER-2-15-0.tar.gz'; brotli='google-brotli-v1.2.1.tar.gz'
        bzip2='bzip2-1.0.8.tar.gz'; libpng='pnggroup-libpng-v1.6.59.tar.gz'; zlib='madler-zlib-v1.4.tar.gz'
    }
    foreach ($name in 'freetype','brotli','bzip2','libpng','zlib','vcpkg-cmake','vcpkg-cmake-config') {
        $arch=$native.packages[$name].arch
        $share="installed/$arch/share/$name"
        $path="$share/vcpkg.spdx.json"
        $spdx=$Utf8.GetString((Read-SourceBytes "$root/$path" $native.hashes[$path])) | ConvertFrom-Json -AsHashtable
        $path="$share/vcpkg_abi_info.txt"
        $abi=$Utf8.GetString((Read-SourceBytes "$root/$path" $native.hashes[$path]))
        if ($abi -cnotmatch '(?m)^triplet_abi ([a-f0-9]{64})-([a-f0-9]{64})-' ) { throw 'Missing native build script hashes' }
        $files["vcpkg/triplets/$arch.cmake"]=Read-SourceBytes "$root/triplets/$arch.cmake" $Matches[1]
        $files['vcpkg/scripts/toolchains/windows.cmake']=Read-SourceBytes "$root/scripts/toolchains/windows.cmake" $Matches[2]
        if ($abi -cnotmatch '(?m)^ports\.cmake ([a-f0-9]{64})\r?$') { throw 'Missing ports.cmake hash' }
        $files['vcpkg/scripts/ports.cmake']=Read-SourceBytes "$root/scripts/ports.cmake" $Matches[1]
        $ports=@($spdx.files | Where-Object { $_.SPDXID -clike 'SPDXRef-port-file-*' })
        if ('./portfile.cmake' -cnotin $ports.fileName -or './vcpkg.json' -cnotin $ports.fileName) {
            throw 'Incomplete port file list'
        }
        foreach ($port in $ports) {
            if (!$port.fileName.StartsWith('./') -or $port.checksums.Count -ne 1 -or
                $port.checksums[0].algorithm -cne 'SHA256') { throw 'Unverified port file' }
            $relative="ports/$name/"+$port.fileName.Substring(2)
            Assert-StageName $relative
            $files.Add("vcpkg/$relative",(Read-SourceBytes "$root/$relative" $port.checksums[0].checksumValue))
        }
        $resources=@($spdx.packages | Where-Object { $_.SPDXID -clike 'SPDXRef-resource-*' })
        if (!$archives.ContainsKey($name) -and !$resources.Count) { continue }
        if (!$archives.ContainsKey($name) -or $resources.Count -ne 1 -or $resources[0].checksums.Count -ne 1 -or
            $resources[0].checksums[0].algorithm -cne 'SHA512') { throw 'Unexpected native source resources' }
        $path="downloads/$($archives[$name])"
        $files.Add("vcpkg/$path",(Read-SourceBytes "$root/$path" $resources[0].checksums[0].checksumValue))
    }
    foreach ($notice in 'LICENSE.txt','NOTICE.txt','NOTICE_pt.txt') {
        $files.Add("vcpkg/$notice",(Read-SourceText $root $native.revision $notice))
    }
}

# A locked build may need packages for resolution even when rustc emits no
# artifact for them. Match the Windows metadata graph and the actual build
# separately. Neither a different local package nor a registry mirror qualifies.
function Get-SourceCrates($metadata,$checksums,[array]$compiled) {
    $root=$metadata.resolve.root
    if ($metadata.version -ne 1 -or $metadata.workspace_root -cne $Repo -or
        $metadata.workspace_members.Count -ne 1 -or $metadata.workspace_members[0] -cne $root -or
        $metadata.packages.Count -ne $metadata.resolve.nodes.Count -or !$compiled.Count) {
        throw 'Unexpected source workspace'
    }
    $registry='registry+https://github.com/rust-lang/crates.io-index'
    $available=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $resolved=[Collections.Generic.SortedSet[string]]::new([StringComparer]::Ordinal)
    foreach ($package in $metadata.packages) {
        if (!$available.Add($package.id)) { throw 'Duplicate source package' }
        if ($package.id -ceq $root) {
            if ($package.source -or $package.name -cne 'f1t-rust' -or
                $package.manifest_path -cne "$Repo\Cargo.toml") { throw 'Unexpected local source' }
            continue
        }
        $id="$($package.name)@$($package.version)"
        if ($package.source -cne $registry -or $package.id -cne "$registry#$id" -or
            !$checksums.ContainsKey($id) -or !$resolved.Add($id)) { throw 'Unverified registry source' }
    }
    $nodes=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($node in $metadata.resolve.nodes) {
        if (!$available.Contains($node.id) -or !$nodes.Add($node.id) -or
            !$available.IsSupersetOf([string[]]$node.dependencies)) { throw 'Incomplete source graph' }
    }
    if (!$nodes.Contains($root)) { throw 'Missing source root' }
    $built=[Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($crate in $compiled) {
        $id="$($crate.name)@$($crate.version)"
        if (!$resolved.Contains($id) -or !$built.Add($id) -or
            $crate.sha256 -cne $checksums[$id]) { throw 'Source graph omits or changes a compiler input' }
    }
    foreach ($id in $resolved) {
        $name,$version=$id.Split('@')
        [ordered]@{name=$name;version=$version;sha256=$checksums[$id];compiled=$built.Contains($id)}
    }
}

function Get-StagedSources($core,[array]$crates) {
    if ($core.source.dirty) { throw 'Source staging requires a clean Core' }
    Assert-RustLibraryRelease $core.rust
    if (!$crates.Count) { throw 'Missing source inventory' }
    $null=Get-ImGuiNotice $core.source.inputs @($crates | Where-Object { $_.compiled })
    $files=[ordered]@{}
    $tracked=(Read-Tool git.exe @('ls-files','--cached','-z')).Split([char]0)
    foreach ($key in $core.source.inputs.Keys) {
        Assert-StageName $key
        if ($key -cnotin $tracked) { throw 'Untracked source input' }
        $files.Add("project/$key",(Read-SourceBytes "$Repo/$key" $core.source.inputs[$key]))
    }
    foreach ($key in 'README.md','CHANGELOG.md','docs/local-verification.md','docs/unreleased.md','docs/release-review.md') {
        if ($key -cnotin $tracked) { throw 'Missing source instructions' }
        $files.Add("project/$key",(Read-SourceText $Repo $core.source.head $key))
    }
    $cache="$(Get-CargoRoot)/registry/cache/index.crates.io-1949cf8c6b5b557f"
    Assert-PlainPath $cache
    foreach ($crate in $crates) {
        $name="$($crate.name)-$($crate.version).crate"
        Assert-StageName $name
        $files.Add("crates/$name",(Read-SourceBytes "$cache/$name" $crate.sha256))
    }
    Add-NativeSources $files $core.native.vcpkg
    $src='rust-src-1.100.1.tar.xz'
    $files.Add("rust/$src",(Read-SourceBytes "$Artifacts/$src" '7FA2B6310C255785F6567C5745B38A7C75070703F777D0C8C53A867019B31128'))
    $files
}

function Write-StagedSources([string]$path,$files) {
    $seen=[Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
    foreach ($key in $files.Keys) {
        Assert-StageName $key
        if (!$seen.Add($key)) { throw 'Duplicate source name' }
        if ($key -ceq 'STAGING.json') { Assert-DistributionEntry $key $files[$key] }
    }
    $zip=[IO.Compression.ZipFile]::Open($path,'Create')
    try {
        foreach ($key in $files.Keys) {
            $entry=$zip.CreateEntry($key)
            $entry.LastWriteTime=[DateTimeOffset]::new(2000,1,1,0,0,0,[TimeSpan]::Zero)
            $entry.ExternalAttributes=32
            $out=$entry.Open()
            try { $out.Write($files[$key]) } finally { $out.Dispose() }
        }
    } finally { $zip.Dispose() }
}

function Assert-StagedSources([string]$path,$files) {
    $reader=[IO.Compression.ZipFile]::OpenRead($path)
    try {
        if ($reader.Entries.Count -ne $files.Count) { throw 'Incomplete source archive' }
        $index=0
        foreach ($key in $files.Keys) {
            $entry=$reader.Entries[$index++]
            if ($entry.FullName -cne $key -or $entry.Length -ne $files[$key].Length -or
                $entry.ExternalAttributes -ne 32) { throw 'Unexpected source archive entry' }
            $inputStream=$entry.Open()
            try {
                $actual=[byte[]]::new($entry.Length)
                $inputStream.ReadExactly($actual,0,$actual.Length)
                if ($inputStream.ReadByte() -ne -1 -or ![Linq.Enumerable]::SequenceEqual[byte]($actual,$files[$key])) {
                    throw 'Changed source archive bytes'
                }
            } finally { $inputStream.Dispose() }
        }
    } finally { $reader.Dispose() }
}
