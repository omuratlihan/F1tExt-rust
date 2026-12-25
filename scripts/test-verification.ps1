#requires -Version 7.6
[CmdletBinding()]
param()
. "$PSScriptRoot/lib/common.ps1"
. "$PSScriptRoot/lib/toolchain.ps1"
. "$PSScriptRoot/lib/core.ps1"
. "$PSScriptRoot/lib/desktop.ps1"
. "$PSScriptRoot/lib/bundle.ps1"
. "$PSScriptRoot/lib/offscreen.ps1"

function Confirm-Control([string]$label,[bool]$ok) {
    if (!$ok) { throw "Control failed $label" }
    $run.controls.Add($label)
    Write-Host "PASS $label"
}

function Confirm-Refusal([string]$label,[scriptblock]$check,[string]$expected) {
    $refused=$false
    try { & $check | Out-Null }
    catch {
        if ($_.Exception.Message -notmatch $expected) { throw }
        $refused=$true
    }
    Confirm-Control $label $refused
}

function Test-NativeRunner {
    $pwsh="$PSHOME/pwsh.exe"
    $stub="$dir/çalışma örneği.ps1"
    [IO.File]::WriteAllText($stub,@'
param([string]$mode,[string]$value)
[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
[Console]::WriteLine($value)
if ($mode -eq 'fail') { exit 23 }
if ($mode -eq 'hang') { Start-Sleep -Seconds 60 }
'@)
    $prefix=@('-NoProfile','-NonInteractive','-File',$stub)
    $value='two words İzmir 雪 "quoted" \'
    $path=New-OwnedDirectory "$ev/arguments"
    Invoke-CommandStep arguments $pwsh ($prefix+@('echo',$value)) $path
    Confirm-Control 'Unicode argument preserved' ([IO.File]::ReadAllText("$path/stdout.log").TrimEnd() -ceq $value)
    Confirm-Refusal 'single assembled string' { New-ChildInfo $pwsh 'fake arg' $dir @{} } 'array'
    Confirm-Refusal 'nested argument' { New-ChildInfo $pwsh @('x',@('y','z')) $dir @{} } 'Invalid native argument'

    $path=New-OwnedDirectory "$ev/nonzero"
    Confirm-Refusal 'printed PASS with nonzero exit' {
        Invoke-CommandStep nonzero $pwsh ($prefix+@('fail','PASS')) $path
    } 'exit 23'
    $step=Read-JsonFile "$path/step.json"
    Confirm-Control 'native status survived logging' ($step.exit -eq 23 -and $step.failure -ceq 'native' -and
        $step.status -ceq 'FAIL' -and [IO.File]::ReadAllText("$path/stdout.log").Trim() -ceq 'PASS')

    $other=[Diagnostics.Process]::Start((New-ChildInfo $pwsh ($prefix+@('hang','unrelated')) $dir @{}))
    try {
        $path=New-OwnedDirectory "$ev/timeout"
        Confirm-Refusal 'bounded timeout' {
            Invoke-CommandStep timeout $pwsh ($prefix+@('hang','PASS')) $path -Seconds 2
        } 'Timeout timeout'
        $timed=Read-JsonFile "$path/step.json"
        Confirm-Control 'only owned child stopped' ($timed.failure -ceq 'timeout' -and !$other.HasExited -and
            !(Get-Process -Id $timed.pid -ErrorAction SilentlyContinue))
        $path=New-OwnedDirectory "$ev/interrupt"
        Confirm-Refusal 'interrupted driver' {
            Invoke-CommandStep interrupt $pwsh ($prefix+@('hang','PASS')) $path -Interact { throw 'injected interruption' }
        } 'injected interruption'
        $interrupted=Read-JsonFile "$path/step.json"
        Confirm-Control 'interrupted nonpassing and cleaned' ($interrupted.status -ceq 'FAIL' -and !$other.HasExited -and
            !(Get-Process -Id $interrupted.pid -ErrorAction SilentlyContinue))
    } finally {
        if (!$other.HasExited) { $other.Kill(); if (!$other.WaitForExit(4000)) { throw 'sentinel cleanup' } }
        $other.Dispose()
    }
}

function Test-OffscreenContract {
    $cases=@(Get-OffscreenPlan)
    $names=@($cases|ForEach-Object {$_.name})
    $prior=@($cases | Where-Object { $_.page -cne 'build-review' -and $_.dpi -ne 175 })
    Confirm-Control '68 unique synthetic cases' ($prior.Count -eq 68 -and ($prior.name | Sort-Object -Unique).Count -eq 68)
    Confirm-Control '81 unique cases with deletion review and 175% scaling' ($cases.Count -eq 81 -and ($names | Sort-Object -Unique).Count -eq 81)
    foreach ($backend in 'dx','gl') {
        $valid=$true
        foreach ($case in $cases) {
            $options=@(Get-OffscreenArguments $case $backend)
            if (($options -join ' ') -cnotmatch ('^--capture-(?:layout|history|waiting|loading|empty|failed|detail-failed|detail|launch|settings|privacy|save-error|game|draft|postgame|report|builds|build-review|players|player-result|profile|tools|automation (?:ack|confirmed|reject|unknown|stale|instant|late|ban|chat|honor-lost|lobby-lost)) '+
                'frame\.ppm --dpi=(?:100|125|150|175|200)(?: --minimum)?(?: --measure)?(?: --opengl)?$') -or
                ($backend -ceq 'gl') -ne ('--opengl' -cin $options) -or
                ($case.measure -and ($case.page -cne 'layout' -or $case.minimum))) { $valid=$false }
        }
        Confirm-Control "fixed capture-only arguments $backend" $valid
    }
    foreach ($scale in 100,125,150,175,200) {
        $pages=@($cases|Where-Object { $_.minimum -and $_.dpi -eq $scale }|ForEach-Object { $_.page })
        Confirm-Control "minimum layout $scale" (($pages -join ',') -ceq 'layout,game,draft,settings,detail,save-error,player-result,build-review')
    }
    $sample="$ev/sample.txt"
    $example='Synthetic samples ready_us=400 startup_cpu_us=80 submissions=120 submit_us=40 redraw_cpu_us=20 working_before=200 working_after=300 peak=500'
    [IO.File]::WriteAllText($sample,$example)
    $reading=Read-RenderSample $sample
    Confirm-Control 'measured working set and CPU' ($reading.peak -eq 500 -and $reading.redrawCpuUs -eq 20 -and $reading.readyUs -eq 400)
    [IO.File]::WriteAllText($sample,$example.Replace('peak=500','peak=250'))
    Confirm-Refusal 'invalid peak memory' { Read-RenderSample $sample } 'Inconsistent process sample'
    [IO.File]::WriteAllText($sample,($example+[char]10+$example))
    Confirm-Refusal 'duplicate measurements' { Read-RenderSample $sample } 'Missing or malformed'
    $blank=New-OwnedDirectory "$ev/solid"
    [IO.File]::WriteAllLines("$blank/stdout.log",@('Renderer: OpenGL','Font atlas: built',
        'OFFSCREEN/SYNTHETIC scale=1 elapsed_ms=1','Saved synthetic layout at 765x560'),$Utf8)
    [IO.File]::WriteAllText("$blank/stderr.log",'')
    $frame=[IO.File]::Open("$blank/frame.ppm",'CreateNew')
    try {
        $frame.Write($Utf8.GetBytes("P6`n765 560`n255`n"))
        $frame.Write([byte[]]::new(765*560*3))
    } finally { $frame.Dispose() }
    Confirm-Refusal 'reject uniform PPM despite successful trace' { Assert-Capture $blank OpenGL built } 'Uniform capture'
}

function Test-PrivatePaths {
    $flags=(Get-PrivateBuildFlags "$Repo\target\sample") -split [char]31
    Confirm-Control 'static runtime and private PDB location' (
        'target-feature=+crt-static' -cin $flags -and 'link-arg=/PDBALTPATH:%_PDB%' -cin $flags)
    Confirm-Control 'build source mapping preserves spaces' (
        "--remap-path-prefix=$Repo=/src" -cin $flags -and "--remap-path-prefix=$Repo\target\sample=/build" -cin $flags)
    $private=[Text.Encoding]::Unicode.GetBytes("$env:USERPROFILE\synthetic")
    Confirm-Refusal 'reject UTF-16 profile' { Assert-DistributionBytes $private } 'Private path'
    Confirm-Refusal 'reject odd UTF-16 profile' { Assert-DistributionBytes ([byte[]](@(0)+$private)) } 'Private path'
    Confirm-Refusal 'reject UTF-8 checkout' { Assert-DistributionBytes $Utf8.GetBytes($Repo) } 'Private path'
    Confirm-Refusal 'reject synthetic token' {
        Assert-DistributionBytes $Utf8.GetBytes(('gh'+'p_'+('x'*36)))
    } 'Potential credential'
    Confirm-Refusal 'case independent credential on localized Windows' {
        Assert-DistributionBytes $Utf8.GetBytes(('AUTHORIZATION: BASIC '+('x'*24)))
    } 'Potential credential'
    Confirm-Refusal 'require assertion marker in EXE' { Assert-DistributionBytes ([byte[]](77,90)) -Executable } 'assertion marker'
    Assert-DistributionBytes ([Text.Encoding]::Unicode.GetBytes("Dear ImGui")) -Executable
    Confirm-Control 'public component marker' $true
    $originalCargo=$env:CARGO_HOME
    try {
        $env:CARGO_HOME='X:\synthetic caches\cargo\'
        $target="$Repo\target\sample"
        $mappings=@((Get-PrivateBuildFlags $target) -split [char]31 -clike '--remap-path-prefix=*')
        $sample='"'+($mappings -join '" "')+'"'
        Assert-SourceMappings $sample $target
        Confirm-Control 'verify full mapping order' ($mappings.Count -eq 8)
        Confirm-Refusal 'missing custom cargo mapping' {
            Assert-SourceMappings $sample.Replace($mappings[2],'') $target
        } 'source path mappings'
        Confirm-Refusal 'duplicate prefix overrides mapping' {
            Assert-SourceMappings $sample.Replace($mappings[2],$mappings[3]) $target
        } 'source path mappings'
        Confirm-Refusal 'reject custom cargo root' {
            Assert-DistributionBytes $Utf8.GetBytes('X:\synthetic caches\cargo\registry')
        } 'Private path'
        Confirm-Refusal 'reject custom cargo slash root' {
            Assert-DistributionBytes ([Text.Encoding]::Unicode.GetBytes('x:/synthetic caches/cargo/registry'))
        } 'Private path'
    } finally { $env:CARGO_HOME=$originalCargo }
}

function Test-Qualification {
    $path="$ev/arguments"
    $binary="$ev/control.exe"
    [IO.File]::WriteAllText($binary,'first')
    $artifact=@{size=5;sha256=Get-Sha $binary}
    Assert-Binary $artifact $binary
    Confirm-Refusal 'missing candidate' { Assert-Binary $artifact "$ev/absent.exe" } '.'
    [IO.File]::WriteAllText($binary,'other')
    Confirm-Refusal 'same-size substitution' { Assert-Binary $artifact $binary } 'corrupt'
    $record=@{id=$run.id;driver='counter';status='PASS';sha256=$artifact.sha256;cases='counter';ms=15}
    $file="$path/observed.json"
    Confirm-Refusal 'exit zero, no observation' { Assert-DriverRecord (Read-JsonFile $file) $run.id counter $artifact } '.'
    [IO.File]::WriteAllText($file,'{')
    Confirm-Refusal 'exit zero, truncated observation' { Assert-DriverRecord (Read-JsonFile $file) $run.id counter $artifact } '.'
    Write-Record $file $record
    Assert-DriverRecord (Read-JsonFile $file) $run.id counter $artifact
    Confirm-Refusal 'exit zero, wrong run' { Assert-DriverRecord (Read-JsonFile $file) 'other' counter $artifact } 'invalid driver'
    Confirm-Refusal 'wrong binary hash' { Assert-DriverRecord $record $run.id counter @{sha256='x'} } 'invalid driver'
    $source=Get-Source
    $changed=Read-JsonFileAfterWrite $source "$ev/source.json"
    $changed.inputs['Cargo.lock']='changed'
    Confirm-Refusal 'stale source' { Assert-Source $source $changed } 'changed'
    Confirm-Refusal 'unreserved desktop' { Assert-Reserved $false } 'BLOCKED'
    $inputStamp=1
    Confirm-Refusal 'interference' { Assert-Idle 2 } 'BLOCKED'
    $sample=@{seconds=30.2;expired=0;presents=0;waits=1}
    Assert-InvalidSample $sample 'simulated_zero=true sampling sample seconds' 30.2 $false
    foreach ($field in 'expired','presents') {
        $sample[$field]=1
        Confirm-Refusal "invalid surface $field" { Assert-InvalidSample $sample 'simulated_zero=true sampling sample seconds' 30.2 $false } 'Invalid surface'
        $sample[$field]=0
    }
    $root=New-OwnedDirectory "$ev/partial"
    [IO.File]::WriteAllText("$root/stdout.log","done`nfrag")
    Confirm-Control 'partial lines deferred' ((@(Get-Trace) -join ',') -ceq 'done')
    [IO.File]::AppendAllText("$root/stdout.log","ment`n")
    Confirm-Control 'completed line recovered' ((@(Get-Trace) -join ',') -ceq 'done,fragment')
    $prior=Invoke-Attempt control 'success' { [IO.File]::WriteAllText("$ev/result",'ok') }
    $state=@{}
    Confirm-Refusal 'second attempt fails' {
        Invoke-Attempt control 'expected failure' { $state.id=$run.id; throw 'synthetic rejection' }
    } 'control-.* FAIL'
    $null=Import-Attempt $prior control
    Confirm-Refusal 'prior success cannot qualify failed attempt' { Import-Attempt $state.id control } 'Incomplete'
    Confirm-Refusal 'cross-kind receipt' { Import-Attempt $prior core } 'Invalid'
    [IO.File]::AppendAllText("$Artifacts/$prior/evidence/result",'tamper')
    Confirm-Refusal 'changed evidence after seal' { Import-Attempt $prior control } 'Incomplete'
}

function Read-JsonFileAfterWrite($data,[string]$path) {
    Write-Record $path $data
    Read-JsonFile $path
}

function Test-DesktopLease {
    $session = [Diagnostics.Process]::GetCurrentProcess().SessionId
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $record = @{schema='desktop-reservation/1'; project='F1tExt'; machine=[Environment]::MachineName
        session=[long]$session; environment='HOST NATIVE'; exclusive=$true; cooperating=$false
        foregroundPid=[long]$PID; start=$now; expires=($now+120)}
    Confirm-Refusal 'independent host confirmation required' { Assert-ReservationRecord $record $session $now } 'BLOCKED'
    $record.cooperating=$true
    $array = ConvertFrom-Json -NoEnumerate -AsHashtable -InputObject ("[" + (Get-Json $record) + "]")
    try { Assert-ReservationRecord $array $session $now; throw 'Accepted singleton array' }
    catch { if ($_.Exception.Message -notmatch 'BLOCKED invalid reservation root') { throw } }
    foreach ($key in 'schema','project','machine','environment') {
        $bad=$record.Clone()
        $bad[$key]=$true
        try { Assert-ReservationRecord $bad $session $now }
        catch { if ($_.Exception.Message -match 'BLOCKED reservation requires text fields') { continue }; throw }
        throw "Accepted malformed reservation $key"
    }
    Confirm-Refusal 'expired reservation' { Assert-ReservationRecord $record $session ($now+120) } 'BLOCKED'
    Confirm-Refusal 'wrong session' { Assert-ReservationRecord $record ($session+1) $now } 'BLOCKED'
    Confirm-Control 'recent and ambiguous input rejected' (
        [DesktopState]::Quiet(1,20000) -and ![DesktopState]::Quiet(0,20000) -and
        ![DesktopState]::Quiet(19999,20000) -and ![DesktopState]::Quiet(20001,20000))
    $root=New-OwnedDirectory "$dir/lease-test"
    $name="Local\F1tExt-$($run.id)"
    $lease=Enter-DesktopLease $root $name $record
    try {
        Assert-DesktopLease $lease
        Confirm-Refusal 'exclusive lease file' { Enter-DesktopLease $root "$name-other" $record } 'BLOCKED'
        $lease.owner.expires=$now
        Confirm-Refusal 'expired lease cannot drive input' { Assert-DesktopLease $lease } 'BLOCKED'
    } finally { Exit-DesktopLease $lease }
    Confirm-Control 'lease cleanup' (!(Test-Path -LiteralPath "$root/lease.json"))
    $reservationPath="$root/reservation.json"
    Write-Record $reservationPath $record
    $reservationSeal=Get-Sha $reservationPath
    Assert-ReservationCurrent
    $record.exclusive=$false
    Write-Record $reservationPath $record
    Confirm-Refusal 'reservation revoked' { Assert-ReservationCurrent } 'BLOCKED reservation changed'
    $record.exclusive=$true
    $lease=Enter-DesktopLease $root $name $record
    Exit-DesktopLease $lease -Interrupted
    Confirm-Refusal 'unknown lease retained' { Enter-DesktopLease $root $name $record } 'BLOCKED'
    Confirm-Control 'lease bytes unchanged' ((Get-Sha "$root/lease.json") -ceq $lease.seal)
}

function Test-DistributionInputs {
    $log="$ev/compiler.json"
    $lockHash=Get-Sha "$Repo/Cargo.lock"
    $record=@{reason='compiler-artifact';package_id='registry+https://github.com/rust-lang/crates.io-index#imgui@0.12.0'}
    [IO.File]::WriteAllLines($log,@((Get-Json $record),(Get-Json $record)),$Utf8)
    $digest=Get-Sha $log
    $compiled=@(Get-CompiledCrates $log $lockHash $digest)
    Confirm-Control 'one checksum per compiled registry version' ($compiled.Count -eq 1 -and
        $compiled[0].name -ceq 'imgui' -and $compiled[0].sha256 -cmatch '^[0-9A-F]{64}$')
    Confirm-Refusal 'substituted crate archive' { Read-CrateNotices $compiled[0] $log } 'checksum mismatch'
    Confirm-Refusal 'stale dependency inventory' { Get-CompiledCrates $log 'different' $digest } 'Cargo lock changed'
    $record.package_id='registry+https://github.com/rust-lang/crates.io-index#unlisted@0.0.0'
    [IO.File]::WriteAllText($log,(Get-Json $record),$Utf8)
    Confirm-Refusal 'changed build log' { Get-CompiledCrates $log $lockHash $digest } 'Build inventory changed'
    Confirm-Refusal 'unlisted crate input' { Get-CompiledCrates $log $lockHash (Get-Sha $log) } 'Unverified compiler input'
    $record.package_id='path+file:///X:/synthetic#f1t-rust@0.1.0'
    [IO.File]::WriteAllText($log,(Get-Json $record),$Utf8)
    Confirm-Refusal 'unrelated local package' { Get-CompiledCrates $log $lockHash (Get-Sha $log) } 'Unknown local compiler input'
    Confirm-Refusal 'dirty rehearsal' { Get-RehearsalFiles @{source=@{dirty=$true}} } 'clean Core receipt'
    Confirm-Refusal 'rehearsal cannot qualify a package' {
        Import-Attempt ('rehearsal-'+('0'*32)) package
    } 'Invalid package run ID'
}

function Test-Archive {
    Confirm-Refusal 'reject private path in packed instructions' {
        Write-Candidate "$ev/unsafe.zip" @{'READ-ME.txt'=$Utf8.GetBytes($Repo.Replace('\','/'))}
    } 'Private path'
    Confirm-Refusal 'reject credential in packed provenance' {
        Write-Candidate "$ev/unsafe.zip" @{'provenance.json'=$Utf8.GetBytes(('gh'+'p_'+('x'*36)))}
    } 'Potential credential'
    Confirm-Refusal 'reject escaped path in nested JSON' {
        $json=Get-Json @{Keys=@('unrelated');items=@(@{checkout='X:\Users\synthetic\project'})}
        Write-Candidate "$ev/unsafe.zip" @{'provenance.json'=$Utf8.GetBytes($json)}
    } 'Private path'
    if (Test-Path -LiteralPath "$ev/unsafe.zip") {throw 'Created unsafe archive'}
    $files=[ordered]@{'f1t-rust.exe'=$Utf8.GetBytes('stub');'inventory.json'=$Utf8.GetBytes('{}')}
    $zip="$ev/fixture.zip"
    Write-Candidate $zip $files
    $digest=Get-Sha $zip
    $repeat="$ev/reproduced.zip"
    Write-Candidate $repeat $files
    $reader=[IO.Compression.ZipFile]::OpenRead($repeat)
    try {
        Confirm-Control 'repeatable ZIP from identical bytes' ((Get-Sha $repeat) -ceq $digest -and
            $reader.Entries[0].LastWriteTime.Year -eq 2000)
    } finally { $reader.Dispose() }
    $extracted="$ev/extracted"
    Expand-CheckedCandidate $zip $digest $files $extracted
    [IO.File]::WriteAllText("$extracted/f1t-rust.exe",'evil')
    Confirm-Refusal 'modified extraction before probe' { Assert-Payload $files $extracted } 'content mismatch'
    Confirm-Refusal 'wrong archive digest' { Expand-CheckedCandidate $zip 'x' $files "$ev/blocked" } 'hash mismatch'
    foreach ($type in 'traversal','absolute','alias','duplicate','unexpected','link','inventory','substitution') {
        $bad="$ev/$type.zip"
        [IO.File]::Copy($zip,$bad)
        $archive=[IO.Compression.ZipFile]::Open($bad,'Update')
        try {
            $exe=$archive.GetEntry('f1t-rust.exe')
            switch ($type) {
                link { $exe.ExternalAttributes=-1610612736 }
                inventory {
                    $s=$archive.GetEntry('inventory.json').Open()
                    try { $s.WriteByte(91) } finally { $s.Dispose() }
                }
                substitution {
                    $s=$exe.Open()
                    try { $s.WriteByte(65) } finally { $s.Dispose() }
                }
                default {
                    $archive.GetEntry('inventory.json').Delete()
                    $paths=@{traversal='../x';absolute='C:\x';alias='F1T-RUST.EXE';duplicate='f1t-rust.exe';unexpected='other'}
                    $copy=$archive.CreateEntry($paths[$type])
                    $copy.ExternalAttributes=32
                    $s=$copy.Open()
                    try { $s.Write($files['f1t-rust.exe'],0,4) } finally { $s.Dispose() }
                }
            }
        } finally { $archive.Dispose() }
        Confirm-Refusal "reject $type before extraction" {
            Expand-CheckedCandidate $bad (Get-Sha $bad) $files "$ev/blocked"
        } 'archive entry|content mismatch'
        if (Test-Path -LiteralPath "$ev/blocked") { throw 'Wrote before validation' }
    }
}

$null=Invoke-Attempt tooling 'Controlled negative suite' {
    Add-Type -Path "$PSScriptRoot/lib/Window.cs"
    $run.controls=[Collections.Generic.List[string]]::new()
    $run.source=Get-Source
    Test-NativeRunner
    Test-PrivatePaths
    Test-OffscreenContract
    Test-Qualification
    Test-DesktopLease
    Test-DistributionInputs
    Test-Archive
    Assert-Source $run.source (Get-Source)
    Write-Host "$($run.controls.Count) tooling controls"
}
