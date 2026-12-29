# Private inventory of inputs Cargo actually compiled, including build-time
# crates. Read only hash-matched archives. Never extract archive-provided paths.
function Get-LockedChecksums([string]$lockHash) {
    $lock=[IO.File]::ReadAllBytes("$Repo/Cargo.lock")
    if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($lock)) -cne $lockHash) {
        throw 'Cargo lock changed during inventory'
    }
    $checksums=[Collections.Generic.Dictionary[string,string]]::new([StringComparer]::Ordinal)
    $registry='registry+https://github.com/rust-lang/crates.io-index'
    $pattern='^name = "([A-Za-z0-9_-]+)"\r?\nversion = "([A-Za-z0-9.+-]+)"\r?\nsource = "'+
        [regex]::Escape($registry)+'"\r?\nchecksum = "([0-9a-f]{64})"'
    foreach ($block in $Utf8.GetString($lock) -csplit '(?m)^\[\[package\]\]\r?\n') {
        if ($block -cmatch $pattern) { $checksums.Add("$($Matches[1])@$($Matches[2])",$Matches[3].ToUpperInvariant()) }
    }
    $checksums
}

function Get-CompiledCrates([string]$log,[string]$lockHash,[string]$logHash) {
    $checksums=Get-LockedChecksums $lockHash
    $registry='registry+https://github.com/rust-lang/crates.io-index'
    $compiled=[Collections.Generic.SortedSet[string]]::new([StringComparer]::Ordinal)
    # Use one snapshot for the evidence digest and parsing. This also closes
    # the file handle before reporting any missing or untrusted input.
    $bytes=[IO.File]::ReadAllBytes($log)
    if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)) -cne $logHash) {
        throw 'Build inventory changed'
    }
    foreach ($line in $Utf8.GetString($bytes) -split '\r?\n') {
        if (!$line) { continue }
        $record=ConvertFrom-Json -InputObject $line -AsHashtable
        if ($record.reason -cne 'compiler-artifact') { continue }
        $id=$record.package_id
        if ($id.StartsWith('path+file:',[StringComparison]::Ordinal)) {
            $uri=[uri]$id.Substring(5)
            if (!$uri.IsFile -or $uri.LocalPath -cne $Repo -or
                $uri.Fragment -cnotmatch '^#(?:f1t-rust@)?\d+\.\d+\.\d+$' -or
                $record.target.name -cnotin 'f1t-rust','build-script-build') { throw 'Unknown local compiler input' }
            continue
        }
        if (!$id.StartsWith("$registry#",[StringComparison]::Ordinal) -or
            !$checksums.ContainsKey($id.Substring($registry.Length+1))) { throw 'Unverified compiler input' }
        $null=$compiled.Add($id.Substring($registry.Length+1))
    }
    if (!$compiled.Count) { throw 'Missing registry build inputs' }
    foreach ($id in $compiled) {
        $name,$version=$id.Split('@')
        [ordered]@{name=$name;version=$version;sha256=$checksums[$id]}
    }
}

function Read-CrateNotices($crate,[string]$archive) {
    Assert-PlainPath $archive
    $stream=[IO.File]::OpenRead($archive)
    try {
        if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($stream)) -cne $crate.sha256) {
            throw 'Crate checksum mismatch'
        }
        $stream.Position=0
        $gzip=[IO.Compression.GZipStream]::new($stream,[IO.Compression.CompressionMode]::Decompress)
        $tar=[System.Formats.Tar.TarReader]::new($gzip)
        try {
            $prefix="$($crate.name)-$($crate.version)/"
            $texts=[ordered]@{}
            $license=$null
            while ($entry=$tar.GetNextEntry()) {
                if (!$entry.Name.StartsWith($prefix,[StringComparison]::Ordinal)) { throw 'Invalid crate directory' }
                $file=$entry.Name.Substring($prefix.Length)
                $manifest=$file -ceq 'Cargo.toml'
                $generator=$crate.name -ceq 'gl_generator' -and $file -ceq 'lib.rs'
                $xml=$crate.name -ceq 'khronos_api' -and $file -cin 'api/xml/wgl.xml','api_egl/api/egl.xml'
                $notice=[regex]::IsMatch($file,'(^|/)(licen[cs]e|copying|notice|copyright)[^/]*$','IgnoreCase,CultureInvariant')
                if (!$manifest -and !$notice -and !$generator -and !$xml) { continue }
                if ($entry.EntryType -notin 'RegularFile','V7RegularFile' -or $entry.Length -gt 4MB) {
                    throw 'Unexpected crate notice format'
                }
                $bytes=[byte[]]::new($entry.Length)
                $entry.DataStream.ReadExactly($bytes,0,$bytes.Length)
                $text=$Utf8.GetString($bytes)
                if ($manifest) {
                    if ($text -cnotmatch '(?m)^license = "([^"]+)"\r?$') { throw 'Missing Cargo license' }
                    $license=$Matches[1]
                    continue
                }
                # These two generator crates carry notices in the relevant
                # source headers, with no separate root license file.
                if ($generator) { $text=($text -split '\r?\n\r?\n',2)[0] }
                if ($xml) { $text=[regex]::Match($text,'(?s)(?:<!--|<comment>)(.*?)(?:-->|</comment>)').Groups[1].Value }
                if (!$text.Trim() -or (($generator -or $xml) -and !$text.Contains('Copyright'))) {
                    throw 'Empty or unrecognized notice'
                }
                $texts.Add($file,$text)
            }
            if (!$license -or !$texts.Count -or ($crate.name -ceq 'khronos_api' -and $texts.Count -lt 2)) {
                throw "Missing notices for $($crate.name)"
            }
            $crate.license=$license
            $texts
        } finally { $tar.Dispose(); $gzip.Dispose() }
    } finally { $stream.Dispose() }
}

# Cargo does not report the precompiled standard library as a crate. Pin
# the upstream license texts and static copyright report to this release.
function Assert-RustLibraryRelease($rust) {
    if ($rust.rustc -cnotmatch '(?m)^release: 1\.100\.1\r?$' -or
        $rust.rustc -cnotmatch '(?m)^commit-hash: 20ddd01716a87c0fcf06ae4752d85a4abc15bcdf\r?$') {
        throw 'Unreviewed Rust library release'
    }
}

function Get-RustLibraryNotices($rust) {
    Assert-RustLibraryRelease $rust
    $root=[IO.Path]::GetFullPath("$($rust.bin)/../share/doc/rust")
    $pins=[ordered]@{
        'COPYRIGHT-library.html'='626556344C12679D7CAB2C1AA2CE80DE01937B62C2C88C62F0650A469BE18799'
        'licenses/MIT.txt'='B85DCD3E453D05982552C52B5FC9E0BDD6D23C6F8E844B984A88AF32570B0CC0'
        'licenses/Apache-2.0.txt'='074E6E32C86A4C0EF8B3ED25B721CA23ACA83DF277CD88106EF7177C354615FF'
    }
    $files=[ordered]@{}
    foreach ($path in $pins.Keys) {
        Assert-PlainPath "$root/$path"
        $bytes=[IO.File]::ReadAllBytes("$root/$path")
        if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)) -cne $pins[$path]) {
            throw 'Unexpected Rust library notice'
        }
        $files[$path]=$bytes
    }
    @{files=$files;hashes=$pins}
}

# The crate's standalone license files omit notices carried in C++ comments
# and headers. Review this supplement again if the selected archive changes.
function Get-ImGuiNotice($inputs,[array]$crates) {
    $binding=@($crates | Where-Object { $_.name -ceq 'imgui-sys' })
    if ($binding.Count -ne 1 -or $binding[0].version -cne '0.12.0' -or
        $binding[0].sha256 -cne 'EAD193F9F4B60398E8B8F4AB1483E2321640D87AEEBDAA3E5F44C55633CCD804') {
        throw 'Unreviewed embedded ImGui components'
    }
    $key='native/imgui/NOTICE.txt'
    if (!$inputs.Contains($key)) { throw 'Missing embedded ImGui notice' }
    Assert-PlainPath "$Repo/$key"
    $bytes=[IO.File]::ReadAllBytes("$Repo/$key")
    $text=$Utf8.GetString($bytes).Replace(([string][char]13+[char]10),[string][char]10)
    if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)) -cne $inputs[$key] -or
        (Get-TextHash $text) -cne 'BDB537F54EF0C2D58D313A22C654B8E8EA198E0814AA5D90070564C6FE2C168D') {
        throw 'Unexpected embedded ImGui notice'
    }
    $text
}

function Get-ComponentFiles($core) {
    $log="$Artifacts/$($core.id)/evidence/build/stdout.log"
    $crates=@(Get-CompiledCrates $log $core.source.inputs['Cargo.lock'] $core.evidence['build/stdout.log'])
    $cache="$(Get-CargoRoot)/registry/cache/index.crates.io-1949cf8c6b5b557f"
    Assert-PlainPath $cache
    $notices=[Text.StringBuilder]::new()
    $embedded=Get-ImGuiNotice $core.source.inputs $crates
    $null=$notices.AppendLine('===== imgui-sys / native/imgui/NOTICE.txt =====').AppendLine($embedded)
    $library=Get-RustLibraryNotices $core.rust
    foreach ($path in 'licenses/MIT.txt','licenses/Apache-2.0.txt') {
        $null=$notices.AppendLine("===== Rust 1.100.1 / $path =====").AppendLine($Utf8.GetString($library.files[$path]))
    }
    foreach ($crate in $crates) {
        $package="$($crate.name)-$($crate.version)"
        $texts=Read-CrateNotices $crate "$cache/$package.crate"
        $crate.notices=@($texts.Keys)
        foreach ($key in $texts.Keys) {
            $null=$notices.AppendLine("===== $package / $key =====").AppendLine($texts[$key])
        }
    }
    $vcpkg=$core.native.vcpkg
    $ports=@(foreach ($name in 'freetype','brotli','bzip2','libpng','zlib') {
        $path="installed/$($vcpkg.triplet)/share/$name/copyright"
        Assert-PlainPath "$($vcpkg.root)/$path"
        $bytes=[IO.File]::ReadAllBytes("$($vcpkg.root)/$path")
        $hash=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
        if ($hash -cne $vcpkg.hashes[$path]) { throw 'Native copyright changed' }
        $pkg=$vcpkg.packages[$name]
        $null=$notices.AppendLine("===== $name $($pkg.version) / copyright =====").AppendLine($Utf8.GetString($bytes))
        [ordered]@{name=$name;version=$pkg.version;revision=$pkg.revision;abi=$pkg.abi;copyright=$hash}
    })
    $index=[ordered]@{
        scope='Cargo compiler inputs including build tools, Rust library notices and static vcpkg libraries. Redistribution review required.'
        rustLibrary=[ordered]@{version='1.100.1';notices=$library.hashes}
        embedded=[ordered]@{crate='imgui-sys';source='native/imgui/NOTICE.txt';lfSha256=Get-TextHash $embedded}
        lock=$core.source.inputs['Cargo.lock'];crates=$crates;native=$ports
    }
    [ordered]@{
        'components.json'=$Utf8.GetBytes((Get-Json $index))
        'THIRD-PARTY-NOTICES.txt'=$Utf8.GetBytes($notices.ToString())
        'RUST-LIBRARY-COPYRIGHT.html'=$library.files['COPYRIGHT-library.html']
    }
}
