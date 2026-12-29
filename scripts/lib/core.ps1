# One reviewed test inventory, measured independently in each profile. Review and refresh
# the ordinal, pipe-separated name digest when intentional test changes land.
function Read-TestSummary([string]$file) {
    $log = [IO.File]::ReadAllText($file,$Utf8)
    $suite = [regex]::Matches($log,'(?m)^test result: ok\. (\d+) passed; 0 failed; 0 ignored; 0 measured; 0 filtered out;')
    $names = [string[]]@([regex]::Matches($log,'(?m)^test (\S+) \.\.\. ok\r?$') | ForEach-Object { $_.Groups[1].Value })
    [array]::Sort($names,[StringComparer]::Ordinal)
    $digest = Get-TextHash ($names -join '|')
    if ($suite.Count -ne 1 -or $names.Count -ne [int]$suite[0].Groups[1].Value -or
        $digest -cne 'CC6E5BFC6B9DAA21843655E7ADF47FD69A305AABC0E357B1A6F678EA8B08F4CC') {
        throw "Missing or different test inventory $file"
    }
    [ordered]@{passed=$names.Count; nameDigest=$digest}
}

function Save-CompileTrace($native,[string]$targetDir,[string]$path) {
    $commands = @(foreach ($package in 'imgui-sys','f1t-rust') {
        $files = @(Get-ChildItem -LiteralPath "$targetDir/$Target/release/build/$package" -Recurse -File -Filter stdout)
        foreach ($file in $files) {
            foreach ($line in [IO.File]::ReadLines($file.FullName)) {
                if ($line -cmatch '^running: .*"-c" "(?:include_imgui_master_freetype|native/dx11|native/imgui/imgui_impl_dx11)\.cpp"$') {
                    $line.Replace('\\','\')
                }
            }
        }
    })
    Write-Record "$path/native-compile.json" $commands
    Assert-CompileTrace $commands $native
}

function Assert-CompileTrace($commands,$native) {
    if ($commands.Count -ne 3) { throw 'Missing C++ compile records' }
    foreach ($suffix in 'include_imgui_master_freetype.cpp','native/dx11.cpp','native/imgui/imgui_impl_dx11.cpp') {
        $line = @($commands | Where-Object { $_.EndsWith('"' + $suffix + '"') })
        if ($line.Count -ne 1 -or !$line[0].Contains('"' + $native.bin + '\cl.exe"') -or
            !$line[0].Contains('"/FIf1text-assert.h"') -or
            !$line[0].Contains('"-MT"') -or $line[0] -match '[" ](?:-|/)MD' -or
            ($suffix.StartsWith('include_') -and !$line[0].Contains("$($native.vcpkg.root)\installed\x64-windows-static\include"))) {
            throw "Unexpected C++ inputs $suffix"
        }
    }
}

function Assert-SourceMappings([string]$command,[string]$targetDir) {
    # Cargo quotes complete arguments containing spaces. Require both path
    # spellings for each root, in precedence order, with no extra overrides.
    $expected=@((Get-PrivateBuildFlags $targetDir) -split [char]31 -clike '--remap-path-prefix=*')
    $observed=@(foreach ($arg in [regex]::Matches($command,'(?:^|\s)("--remap-path-prefix=[^"]+"|--remap-path-prefix=[^\s"]+)(?=\s|$)')) {
        $arg.Groups[1].Value.Trim('"')
    })
    if ($expected.Count -ne 8 -or $observed.Count -ne $expected.Count -or
        [regex]::Matches($command,'--remap-path-prefix').Count -ne $expected.Count -or
        ($observed -join [char]31) -cne ($expected -join [char]31)) {
        throw 'Unexpected source path mappings'
    }
}

function Assert-DistributionBytes([byte[]]$bytes,[switch]$Executable) {
    # Read both alignments. A UTF-16 literal can follow an odd number of bytes.
    # Report only the type of finding and never echo a path or matched value.
    $hasAssertion=$false
    if (!$bytes.Length) { throw 'Empty distribution entry' }
    $roots=@($Repo,$env:USERPROFILE,(Get-CargoRoot))
    if ($env:RUSTUP_HOME) { $roots+=$env:RUSTUP_HOME }
    $private='(?i)([a-z]:[\\/](?:users|documents and settings|a|actions-runner|_work)[\\/]|\.local-artifacts[\\/]|[\\/]\.cargo[\\/]registry[\\/])'
    $secret='(?:gh[pousr]_[a-zA-Z0-9]{30,}|github_pat_[a-zA-Z0-9_]{36,}|-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----|(?i:authorization:\s*(?:basic|bearer) )[a-zA-Z0-9+/=_.-]{16,})'
    foreach ($alignment in -1,0,1) {
        if ($alignment -eq -1) {
            $text=[Text.Encoding]::UTF8.GetString($bytes)
        } else {
            $text=[Text.Encoding]::Unicode.GetString($bytes,$alignment,$bytes.Length-$alignment)
            if ($text.Contains('Dear ImGui')) { $hasAssertion=$true }
        }
        if ([regex]::IsMatch($text,$private,'CultureInvariant')) { throw 'Private path in distribution entry' }
        foreach ($root in $roots) {
            if ($text.Contains($root.Replace('/','\'),[StringComparison]::OrdinalIgnoreCase) -or
                $text.Contains($root.Replace('\','/'),[StringComparison]::OrdinalIgnoreCase)) {
                throw 'Private path in distribution entry'
            }
        }
        if ([regex]::IsMatch($text,$secret,'CultureInvariant')) { throw 'Potential credential in distribution entry' }
    }
    if ($Executable -and !$hasAssertion) { throw 'Missing native assertion marker' }
}

function Assert-ReproducibleLink([byte[]]$bytes) {
    # The flag alone can be ignored by an unsupported linker. The PE marker
    # confirms the link mode. Only an independent rebuild can show equality.
    $stream=[IO.MemoryStream]::new($bytes,$false)
    try {
        $pe=[System.Reflection.PortableExecutable.PEReader]::new($stream)
        try {
            $entries=@($pe.ReadDebugDirectory() | Where-Object { $_.Type -eq 'Reproducible' })
            if ($pe.PEHeaders.CoffHeader.Machine -ne 'Amd64' -or $entries.Count -ne 1) {
                throw 'Expected one reproducible link marker in x64 executable'
            }
        } finally { $pe.Dispose() }
    } catch [BadImageFormatException] { throw 'Invalid PE image' }
    finally { $stream.Dispose() }
}

function Get-BuildRecord([string]$path,$native,[string]$targetDir) {
    Assert-CompileTrace (Read-JsonFile "$path/native-compile.json") $native
    $records = @(foreach ($line in [IO.File]::ReadLines("$path/stdout.log",$Utf8)) {
        if (!$line) { continue }
        $row = ConvertFrom-Json -InputObject $line -AsHashtable
        if ($row.reason -eq 'compiler-artifact' -and $row.target.name -eq 'f1t-rust' -and
            $row.target.kind -contains 'bin' -and $row.executable -and !$row.profile.test) { $row }
        if ($row.reason -eq 'build-script-executed' -and
            ($row.linked_libs -contains 'static=cimgui' -or $row.linked_libs -contains 'static=f1t_dx11')) { $row }
        if ($row.reason -eq 'build-finished' -and $row.success) { $row }
    })
    $bin = @($records | Where-Object { $_.reason -eq 'compiler-artifact' })
    $imgui = @($records | Where-Object { $_['linked_libs'] -contains 'static=cimgui' })
    $app = @($records | Where-Object { $_['linked_libs'] -contains 'static=f1t_dx11' })
    $search = "native=$($native.vcpkg.root)\installed\x64-windows-static\lib"
    if ($records.Count -ne 4 -or $records[-1].reason -cne 'build-finished' -or $bin.Count -ne 1 -or
        $imgui.Count -ne 1 -or $app.Count -ne 1 -or $search -notin $imgui[0].linked_paths -or
        ($imgui[0].linked_libs -join ',') -cne (($NativeLibs+'static=cimgui') -join ',') -or
        ($app[0].linked_libs -join ',') -cne 'static=f1t_dx11,d3d11,dxgi') { throw 'Unverified Cargo native linkage or artifact' }
    $artifact = $bin[0]
    $exe = [IO.Path]::GetFullPath($artifact.executable)
    $compile = @(Get-Content -LiteralPath "$path/stderr.log" | Where-Object { $_ -match '--crate-name f1t_rust ' })
    if ($exe -cne "$targetDir\$Target\release\f1t-rust.exe" -or
        [IO.Path]::GetFileName($exe) -cne 'f1t-rust.exe' -or $compile.Count -ne 1 -or
        !$compile[0].Contains("--target $Target ") -or !$compile[0].Contains("linker=$($native.bin)\link.exe") -or
        !$compile[0].Contains('link-arg=/PDBALTPATH:%_PDB%') -or
        [regex]::Matches($compile[0],'(?:^|\s|")link-arg=/Brepro(?=\s|"|$)').Count -ne 1 -or
        [regex]::Matches($compile[0],'linker=').Count -ne 1 -or $compile[0].Contains('-crt-static') -or
        !$compile[0].Contains('target-feature=+crt-static') -or $artifact.package_id -cnotmatch '#(?:f1t-rust@)?(\d+\.\d+\.\d+)$') {
        throw 'Unexpected executable, linker, CRT or version'
    }
    $version=$Matches[1]
    Assert-ProductVersion ([Diagnostics.FileVersionInfo]::GetVersionInfo($exe)) $version
    Assert-SourceMappings $compile[0] $targetDir
    $image=[IO.File]::ReadAllBytes($exe)
    Assert-ReproducibleLink $image
    Assert-DistributionBytes $image -Executable
    [ordered]@{
        path=$exe; version=$version; size=$image.LongLength
        sha256=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($image))
        distributionScan='PASS'; mappedPaths=$true; reproducibleLink=$true
        nativeSearch=$search; libraries=@($imgui[0].linked_libs)+@($app[0].linked_libs)
        flags='+crt-static'; linker="$($native.bin)\link.exe"
    }
}

function Assert-ProductVersion($info,[string]$version) {
    $expected="$version.0"
    if ($info.ProductName -cne 'F1tExt' -or $info.OriginalFilename -cne 'f1t-rust.exe' -or
        $info.FileVersion -cne $version -or $info.ProductVersion -cne $version -or
        ($info.FileMajorPart,$info.FileMinorPart,$info.FileBuildPart,$info.FilePrivatePart -join '.') -cne $expected -or
        ($info.ProductMajorPart,$info.ProductMinorPart,$info.ProductBuildPart,$info.ProductPrivatePart -join '.') -cne $expected) {
        throw 'Windows product metadata differs from Cargo'
    }
}

function Get-CoreCommands {
    [ordered]@{
        fmt=@('fmt','--all','--check')
        clippy=@('clippy','--all-targets','--locked','--offline','--','-D','warnings')
        debug=@('test','--locked','--offline')
        release=@('test','--release','--locked','--offline')
        build=@('build','--release','--locked','--offline','-v','--message-format=json-render-diagnostics')
        whitespace=@('diff','--check')
        index=@('diff','--cached','--quiet')
    }
}

function Get-CoreProfile($bootstrap) {
    if ($null -eq $bootstrap) {
        if ($env:GITHUB_ACTIONS -or (Test-Path Env:F1TEXT_WINDOWS_PROFILE)) { throw 'Missing hosted Core gate' }
        return 'local'
    }
    if (!'hosted-windows-2025'.Equals($bootstrap.dispatch.profile) -or
        !$bootstrap.dispatch.profile.Equals($env:F1TEXT_WINDOWS_PROFILE)) { throw 'Invalid Windows profile for hosted Core' }
    $bootstrap.dispatch.profile
}

function Assert-CoreInputs($record,$bootstrap) {
    $profileId = Get-CoreProfile $bootstrap
    if (!$profileId.Equals($record.native.profile)) { throw 'Core profile mismatch' }
    if ($null -ne $bootstrap) {
        Assert-Source $bootstrap.source $record.source
        if ($record.bootstrapId -cne $bootstrap.id -or
            (Get-Json $bootstrap.native) -cne (Get-Json $record.native) -or
            (Get-Json $bootstrap.rust) -cne (Get-Json $record.rust)) { throw 'Core used different dependencies' }
    }
}

function Invoke-Core($bootstrap) {
    try {
        $profileId = Get-CoreProfile $bootstrap
        $run.source = Get-Source
        $run.rust = Get-RustProfile
        $run.native = Get-NativeProfile $profileId
        if ($null -ne $bootstrap) { $run.bootstrapId = $bootstrap.id }
        Assert-CoreInputs $run $bootstrap
        Write-Host "Windows profile $profileId cl=$($run.native.compiler) link=$($run.native.linker) SDK=$($run.native.version)"
        $run.nativeDigest = Get-TextHash (Get-Json $run.native)
        if (Test-Path -LiteralPath "$Repo/.cargo/config","$Repo/rust-toolchain" | Where-Object { $_ }) {
            throw 'Unexpected legacy Cargo or Rust configuration'
        }
        $null=[IO.Directory]::CreateDirectory("$Repo/target")
        Assert-PlainPath "$Repo/target"
        $run.targetDir = New-OwnedDirectory "$Repo/target/q$($run.id.Substring(5,12))"
        $buildEnv = Get-BuildEnvironment $run.rust $run.native $run.targetDir
        $run.target = $Target
        $run.freshTarget = $true
        $run.reuse = if ($null -eq $bootstrap) { 'local crate cache and installed native dependencies' }
                     else { 'job-owned Cargo cache and verified bootstrap libraries' }
        $run.newFiles = @(Assert-DeliveryText)
    } catch { throw "BLOCKED preflight $($_.Exception.Message)" }

    $commands = Get-CoreCommands
    $run.tests = [ordered]@{}
    foreach ($name in $CoreSteps) {
        $logs = New-OwnedDirectory "$ev/$name"
        $tmp = New-OwnedDirectory "$dir/temp/$name"
        $child = $buildEnv + @{APPDATA=$tmp; LOCALAPPDATA=$tmp; TEMP=$tmp; TMP=$tmp}
        if ($name -in 'release','build') { $child.CC_ENABLE_DEBUG_OUTPUT='1' }
        $program = if ($name -in 'whitespace','index') { 'git.exe' } else { "$($run.rust.bin)\cargo.exe" }
        Write-Host "$name $program $($commands[$name])"
        Invoke-CommandStep $name $program $commands[$name] $logs -Environment $child -Seconds 1200
        if (Get-ChildItem -LiteralPath $tmp -Directory -Filter 'f1t-*') { throw "Leaked fixture in $name" }
        if ($name -in 'debug','release') {
            $run.tests[$name] = Read-TestSummary "$logs/stdout.log"
            Write-Host "$name passed $($run.tests[$name].passed)"
        }
        if ($name -eq 'build') {
            Save-CompileTrace $run.native $run.targetDir $logs
            $run.artifact = Get-BuildRecord $logs $run.native $run.targetDir
            $null = New-OwnedDirectory "$dir/candidate"
            [IO.File]::Copy($run.artifact.path,"$dir/candidate/f1t-rust.exe")
        }
    }
    $run.after = Get-Source
    Assert-Source $run.source $run.after
    if ($run.source.status -cne $run.after.status -or (Get-Json (Get-NativeProfile $profileId)) -cne (Get-Json $run.native) -or
        (Get-Json (Get-RustProfile)) -cne (Get-Json $run.rust)) { throw 'Checkout, native or compiler inputs changed' }
    Assert-Binary $run.artifact $run.artifact.path
    Assert-Binary $run.artifact "$dir/candidate/f1t-rust.exe"
}

function Assert-CurrentCore($core) {
    Assert-Source $core.source (Get-Source)
    $candidate="$Artifacts/$($core.id)/candidate"
    Assert-PlainPath $candidate
    if (@(Get-ChildItem -LiteralPath $candidate -Force).Count -ne 1) { throw 'Unexpected candidate content' }
    Assert-Binary $core.artifact "$candidate/f1t-rust.exe"
}

function Import-Core([string]$id,$bootstrap=$null) {
    $core = Import-Attempt $id core
    Assert-CoreInputs $core $bootstrap
    $policy = Get-WindowsPolicy $core.native.profile
    Assert-WindowsProfile $core.native $policy.id (Resolve-Toolset @(Find-VisualStudio) $policy)
    Assert-StepRecords $core
    Assert-Source $core.source $core.after
    Assert-CurrentCore $core
    $commands = Get-CoreCommands
    if ($core.core -cne 'PASS' -or $core.fullLocal -or !$core.freshTarget -or $core.target -cne $Target -or
        !$core.rust.hashes.cargo -or $core.nativeDigest -cne (Get-TextHash (Get-Json $core.native)) -or
        ($core.steps.name -join ',') -cne ($CoreSteps -join ',')) { throw 'Incomplete Core provenance' }
    foreach ($step in $core.steps) {
        $program = if ($step.name -in 'whitespace','index') { 'git.exe' } else { "$($core.rust.bin)\cargo.exe" }
        if ($step.program -cne $program -or $step.cwd -cne $Repo -or $step.exit -ne 0 -or $step.logs -cne $step.name -or
            (Get-Json $step.arguments) -cne (Get-Json $commands[$step.name])) { throw 'Core command mismatch' }
    }
    $logs = "$Artifacts/$id/evidence"
    foreach ($profile in 'debug','release') {
        if ((Get-Json $core.tests[$profile]) -cne (Get-Json (Read-TestSummary "$logs/$profile/stdout.log"))) {
            throw 'Test receipt mismatch'
        }
    }
    if ((Get-Json $core.artifact) -cne (Get-Json (Get-BuildRecord "$logs/build" $core.native $core.targetDir))) {
        throw 'Cargo evidence mismatch'
    }
    $core
}

# End-of-run validation for local consumers. Include the seal, original
# evidence, build tools and executable even after lengthy render runs.
function Assert-CoreLink($original,[string]$seal) {
    $verified=Import-Core $original.id
    if ((Get-Json $verified) -cne (Get-Json $original) -or
        (Get-Sha "$Artifacts/$($original.id)/receipt.json") -cne $seal) {
        throw 'Core record changed'
    }
}
