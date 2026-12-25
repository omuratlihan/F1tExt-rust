#requires -Version 7.6
[CmdletBinding()]
param()
. "$PSScriptRoot/lib/common.ps1"
. "$PSScriptRoot/lib/toolchain.ps1"
. "$PSScriptRoot/lib/core.ps1"
. "$PSScriptRoot/lib/desktop.ps1"
. "$PSScriptRoot/lib/bundle.ps1"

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

function Test-Archive {
    $files=[ordered]@{'f1t-rust.exe'=$Utf8.GetBytes('stub');'inventory.json'=$Utf8.GetBytes('{}')}
    $zip="$ev/fixture.zip"
    Write-Candidate $zip $files
    $digest=Get-Sha $zip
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
    Test-Qualification
    Test-DesktopLease
    Test-Archive
    Assert-Source $run.source (Get-Source)
    Write-Host "$($run.controls.Count) tooling controls"
}
