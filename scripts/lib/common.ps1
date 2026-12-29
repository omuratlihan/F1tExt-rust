#requires -Version 7.6
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
if (!$IsWindows -or ![Environment]::Is64BitProcess) { throw 'Windows x64 PowerShell 7.6+ required' }

$Repo = [IO.Path]::GetFullPath("$PSScriptRoot/../..")
$Artifacts = Join-Path $Repo '.local-artifacts'
$Target = 'x86_64-pc-windows-msvc'
$CoreSteps = 'fmt','clippy','debug','release','build','whitespace','index'
$Drivers = 'counter','counter-guard','regress','pointer','timers','dx-events','gl-events',
    'second-dpi','gl','cache','window-guard','preference-guard','dx-perf','gl-perf','dx-perf2','gl-perf2','stats-delivery'
$ReceiptVersion = 'f1text.local/1'
$Utf8 = [Text.UTF8Encoding]::new($false,$true)

function Get-Sha([string]$file) {
    $stream = [IO.File]::OpenRead($file)
    try { [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($stream)) }
    finally { $stream.Dispose() }
}

function Get-TextHash([string]$text) {
    [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($Utf8.GetBytes($text)))
}

function Get-Json($value) { ConvertTo-Json -InputObject $value -Depth 32 -Compress -WarningAction Stop }

function Read-JsonFile([string]$path) {
    ConvertFrom-Json -AsHashtable -DateKind String -InputObject ([IO.File]::ReadAllText($path,$Utf8))
}

function Write-Record([string]$path,$value) {
    $temp = "$path.pending"
    [IO.File]::WriteAllText($temp,(Get-Json $value),$Utf8)
    [IO.File]::Move($temp,$path,$true)
}

function Assert-PlainPath([string]$path) {
    if ([IO.File]::GetAttributes($path) -band [IO.FileAttributes]::ReparsePoint) {
        throw "Refusing redirected input or output $path"
    }
}

function New-OwnedDirectory([string]$path) {
    # New-Item without Force refuses an existing directory, including accidental reruns.
    (New-Item -ItemType Directory -Path $path -ErrorAction Stop).FullName
}

function Get-Inventory([string]$root) {
    Assert-PlainPath $root
    $files = [ordered]@{}
    foreach ($item in Get-ChildItem -LiteralPath $root -Force -Recurse | Sort-Object FullName) {
        Assert-PlainPath $item.FullName
        if (!$item.PSIsContainer) {
            $relative = [IO.Path]::GetRelativePath($root,$item.FullName).Replace('\','/')
            $files[$relative] = Get-Sha $item.FullName
        }
    }
    $files
}

function Invoke-Attempt([string]$kind,[string]$reason,[scriptblock]$body) {
    $id = "$kind-$([guid]::NewGuid().ToString('N'))"
    $null = [IO.Directory]::CreateDirectory($Artifacts)
    Assert-PlainPath $Artifacts
    $dir = New-OwnedDirectory "$Artifacts/$id"
    $ev = New-OwnedDirectory "$dir/evidence"
    $receipt = "$dir/receipt.json"
    $run = [ordered]@{
        schema=$ReceiptVersion; id=$id; kind=$kind; reason=$reason
        started=[datetime]::UtcNow.ToString('o'); powershell=$PSVersionTable.PSVersion.ToString()
        status='FAIL'; failure='interrupted or incomplete'; fullLocal=$false
        core='NOT RUN'; desktop='NOT RUN'; hosted='DEFERRED'; publicRelease='UNQUALIFIED'
        steps=[Collections.Generic.List[object]]::new(); cleanup=[Collections.Generic.List[string]]::new()
    }
    Write-Record $receipt $run
    Write-Host "$id  $receipt"
    $complete = $false
    try {
        & $body
        if ($run.cleanup.Count) { throw 'cleanup failed' }
        $run.evidence = Get-Inventory $ev
        $complete = $true
    } catch {
        $run.failure = "$($_.Exception.Message) at $($_.ScriptStackTrace)"
        if ($_.Exception.Message -match '^BLOCKED ') { $run.status = 'BLOCKED' }
        [Console]::Error.WriteLine($run.failure)
    } finally {
        if ($complete) {
            $run.status = 'PASS'
            $run.failure = $null
        }
        if ($kind -in 'core','desktop') { $run[$kind] = $run.status }
        $run.fullLocal = $complete -and $run.core -ceq 'PASS' -and $run.desktop -ceq 'PASS'
        $run.finished = [datetime]::UtcNow.ToString('o')
        Write-Record $receipt $run
        [IO.File]::WriteAllText("$receipt.sha256",(Get-Sha $receipt))
        Write-Host "$id $($run.status) Core=$($run.core) Desktop=$($run.desktop) FullLocal=$($run.fullLocal)"
    }
    if (!$complete) { throw "$id $($run.status)" }
    $id
}

function Import-Attempt([string]$id,[string]$kind) {
    if ($id -cnotmatch ('^'+$kind+'-[0-9a-f]{32}\z')) { throw "Invalid $kind run ID" }
    $base = "$Artifacts/$id"
    $file = "$base/receipt.json"
    foreach ($p in $Artifacts,$base,$file,"$file.sha256") { Assert-PlainPath $p }
    $seal = [IO.File]::ReadAllText("$file.sha256")
    if ((Get-Sha $file) -cne $seal) { throw "Broken receipt seal $id" }
    $r = Read-JsonFile $file
    if ((Get-Json $r) -cne [IO.File]::ReadAllText($file,$Utf8) -or
        $r.schema -cne $ReceiptVersion -or $r.kind -cne $kind -or $r.id -cne $id -or
        $r.status -cne 'PASS' -or $r.failure -or !$r.finished -or $r.cleanup.Count -or
        !$r.evidence.Count -or (Get-Json $r.evidence) -cne (Get-Json (Get-Inventory "$base/evidence")) -or
        (Get-Sha $file) -cne $seal) { throw "Incomplete or mismatched $id" }
    $r
}

function New-ChildInfo([string]$program,$arguments,[string]$cwd,[hashtable]$environment) {
    if ($arguments -isnot [array] -or !$arguments.Count) { throw 'Expected a non-empty array of arguments' }
    $info = [Diagnostics.ProcessStartInfo]::new()
    $info.FileName = $program
    $info.WorkingDirectory = $cwd
    $info.UseShellExecute = $false
    $info.CreateNoWindow = $true
    $info.RedirectStandardOutput = $true
    $info.RedirectStandardError = $true
    foreach ($arg in $arguments) {
        if ($arg -isnot [string] -or $arg.Contains([char]0)) { throw 'Invalid native argument' }
        $info.ArgumentList.Add($arg)
    }
    foreach ($key in $environment.Keys) { $info.Environment[$key] = $environment[$key] }
    $info
}

# Use separate, unbuffered file sinks. The GUI reader can observe completed lines while the
# child runs. A pipe that remains open after exit is a harness failure, never an infinite wait.
function Invoke-CommandStep {
    param([string]$Name,[string]$Program,$Arguments,[string]$Directory,
          [string]$Cwd=$Repo,[hashtable]$Environment=@{},[int]$Seconds=60,
          [int]$Expected=0,[scriptblock]$Interact,[scriptblock]$BeforeStart)
    $step = [ordered]@{
        name=$Name; program=$Program; arguments=$Arguments; cwd=$Cwd
        started=[datetime]::UtcNow.ToString('o'); timeout=$Seconds; expected=$Expected
        logs=[IO.Path]::GetRelativePath($ev,$Directory).Replace('\','/'); status='FAIL'
        failure='interrupted'; exit=$null
    }
    $run.steps.Add($step)
    $watch = [Diagnostics.Stopwatch]::StartNew()
    $proc = [Diagnostics.Process]::new()
    $started = $false
    $streams = @()
    $tasks = @()
    try {
        $step.failure = 'harness'
        $proc.StartInfo = New-ChildInfo $Program $Arguments $Cwd $Environment
        foreach ($log in 'stdout','stderr') {
            $streams += [IO.FileStream]::new("$Directory/$log.log",'CreateNew','Write','ReadWrite',1,$true)
        }
        if ($BeforeStart) { & $BeforeStart }
        if (!$proc.Start()) { throw "Cannot launch $Name" }
        $started = $true
        $step.pid = $proc.Id
        $tasks += $proc.StandardOutput.BaseStream.CopyToAsync($streams[0])
        $tasks += $proc.StandardError.BaseStream.CopyToAsync($streams[1])
        if ($Interact) {
            $budget=[FixtureDeadline]::new($proc,$Seconds*1000)
            try { & $Interact | Out-Host }
            finally {
                $budget.Dispose()
                if ($budget.Error) { $run.cleanup.Add("$Name $($budget.Error)") }
                if ($budget.Expired) { $step.failure='timeout' }
            }
        }
        $remaining = $Seconds*1000 - $watch.ElapsedMilliseconds
        if ($remaining -le 0 -or !$proc.WaitForExit($remaining)) {
            $step.failure = 'timeout'
            throw "Timeout $Name"
        }
        $step.exit = $proc.ExitCode
        if (![Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]$tasks,5000)) { throw "Pipe timeout $Name" }
        if ($step.exit -ne $Expected) {
            $step.failure = 'native'
            throw "$Name exit $($step.exit), expected $Expected. See $Directory"
        }
        $step.failure = $null
        $step.status = 'PASS'
    } finally {
        try {
            if ($started -and !$proc.HasExited) {
                $proc.Kill($true)
                if (!$proc.WaitForExit(5000)) { throw 'child termination timed out' }
            }
            if ($started -and $proc.HasExited) { $step.exit = $proc.ExitCode }
            if ($tasks.Count -and ![Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]$tasks,3000)) {
                throw 'output cleanup timed out'
            }
        } catch { $run.cleanup.Add("$Name $($_.Exception.Message)") }
        foreach ($resource in @($proc)+$streams) {
            try { $resource.Dispose() } catch { $run.cleanup.Add("$Name $($_.Exception.Message)") }
        }
        $step.ms = $watch.ElapsedMilliseconds
        try { Write-Record "$Directory/step.json" $step } catch { $run.cleanup.Add("$Name $($_.Exception.Message)") }
    }
}

# Small, read-only discovery queries. Never consume partial output, or collect environment dumps.
function Read-Tool([string]$program,[string[]]$arguments,[hashtable]$environment=@{},[switch]$KeepLineEndings) {
    $p = [Diagnostics.Process]::new()
    try {
        $p.StartInfo = New-ChildInfo $program $arguments $Repo $environment
        $p.StartInfo.StandardOutputEncoding = $Utf8
        if (!$p.Start()) { throw "Cannot start $program" }
        try {
            $stdout = $p.StandardOutput.ReadToEndAsync()
            $stderr = $p.StandardError.ReadToEndAsync()
            if (!$p.WaitForExit(20000)) { throw "Discovery timeout $program" }
            $code = $p.ExitCode
            if (![Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]@($stdout,$stderr),3000)) { throw 'Discovery pipe timeout' }
            if ($code) { throw "$program discovery exit $code $($stderr.Result)" }
            if ($KeepLineEndings) { $stdout.Result }
            else { $stdout.Result.TrimEnd([char[]](13,10)) }
        } finally {
            if (!$p.HasExited) { $p.Kill($true); $null = $p.WaitForExit(4000) }
        }
    } finally { $p.Dispose() }
}

function Get-Source {
    $git = (Get-Command git.exe -CommandType Application | Select-Object -First 1).Source
    if ([IO.Path]::GetFullPath((Read-Tool $git @('rev-parse','--show-toplevel'))) -ne $Repo) {
        throw 'Unexpected working tree'
    }
    $paths = [string[]]((Read-Tool $git @('ls-files','-z','--cached','--others',
        '--','.cargo','.gitignore','Cargo.toml','Cargo.lock','build.rs','rust-toolchain.toml','LICENSE',
        'rust-toolchain','rustfmt.toml','.rustfmt.toml','clippy.toml','.clippy.toml',
        'src','native','scripts','.github/workflows','tools/ci','tests','benches','examples','assets')).Split([char]0,[StringSplitOptions]::RemoveEmptyEntries))
    [array]::Sort($paths,[StringComparer]::Ordinal)
    $hashes = [ordered]@{}
    foreach ($name in $paths) {
        Assert-PlainPath "$Repo/$name"
        $hashes[$name] = Get-Sha "$Repo/$name"
    }
    foreach ($key in 'Cargo.lock','rust-toolchain.toml','scripts/lib/common.ps1','src/main.rs','native/dx11.cpp',
        '.github/workflows/windows-core.yml','tools/ci/hosted.ps1','tools/ci/bootstrap.ps1') {
        if (!$hashes.Contains($key)) { throw "Missing input $key" }
    }
    $state = Read-Tool $git @('--no-optional-locks','-c','core.quotePath=false','status','--short','-uall')
    [ordered]@{
        head=Read-Tool $git @('rev-parse','HEAD')
        branch=Read-Tool $git @('branch','--show-current')
        dirty=!!$state; status=$state; inputs=$hashes; digest=Get-TextHash (Get-Json $hashes)
    }
}

function Assert-DeliveryText {
    $names = (Read-Tool git.exe @('ls-files','-z','--others','--exclude-standard')).Split([char]0,[StringSplitOptions]::RemoveEmptyEntries)
    foreach ($name in $names) {
        if ($name -cnotin '.github/workflows/windows-core.yml','native/version.rc' -and $name -notmatch '\.(ps1|cs|md|toml|rs|txt|json)$') { throw "Unreviewed new file $name" }
        $text = $Utf8.GetString([IO.File]::ReadAllBytes("$Repo/$name"))
        if ($text -match '(?m)[ \t]+\r?$|^(?:<<<<<<<|>>>>>>>|=======)(?:\s|$)|\x00|\r(?!\n)' -or
            $text -notmatch '\n\z' -or $text[0] -eq [char]0xfeff) { throw "Encoding, conflict or whitespace $name" }
    }
    $names
}

function Assert-Source($record,$current) {
    if (!$record.head -or $record.head -cne $current.head -or $record.branch -cne $current.branch -or
        $record.digest -cne $current.digest -or $record.dirty -ne $current.dirty -or $record.status -cne $current.status -or
        (Get-Json $record.inputs) -cne (Get-Json $current.inputs)) { throw 'Source or build inputs changed' }
}

function Assert-Binary($artifact,[string]$exe) {
    Assert-PlainPath $exe
    if (!$artifact.size -or [IO.FileInfo]::new($exe).Length -ne $artifact.size -or
        (Get-Sha $exe) -cne $artifact.sha256) { throw 'Substituted or corrupt executable' }
}

function Assert-StepRecords($record) {
    if (!$record.steps.Count) { throw 'Missing commands' }
    foreach ($s in $record.steps) {
        if ($s.status -cne 'PASS' -or $s.failure -or $null -eq $s.exit -or $s.exit -ne $s.expected -or
            $s.ms -lt 0 -or !$s.arguments.Count -or !$s.program -or $s.logs -cnotmatch '^[a-z0-9-]+(/[a-z0-9-]+)*$' -or
            !$record.evidence["$($s.logs)/stdout.log"] -or !$record.evidence["$($s.logs)/stderr.log"] -or
            (Get-Json $s) -cne (Get-Json (Read-JsonFile "$Artifacts/$($record.id)/evidence/$($s.logs)/step.json"))) {
            throw "Invalid command evidence $($s.name)"
        }
    }
}
