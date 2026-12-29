#requires -Version 7.6
[CmdletBinding()]
param()
. "$PSScriptRoot/lib/common.ps1"
. "$PSScriptRoot/lib/toolchain.ps1"
. "$PSScriptRoot/lib/core.ps1"
. "$PSScriptRoot/lib/desktop.ps1"
. "$PSScriptRoot/lib/bundle.ps1"
. "$PSScriptRoot/lib/source.ps1"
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
    $path=New-OwnedDirectory "$ev/preflight"
    Confirm-Refusal 'revoked before process creation' {
        Invoke-CommandStep preflight $pwsh ($prefix+@('echo','PASS')) $path -BeforeStart { throw 'BLOCKED revoked' }
    } 'BLOCKED revoked'
    $step=Read-JsonFile "$path/step.json"
    Confirm-Control 'preflight refused without child' (!$step.Contains('pid') -and $null -eq $step.exit -and
        $step.status -ceq 'FAIL' -and !(Get-Item -LiteralPath "$path/stdout.log").Length)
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
    Confirm-Control 'request reproducible link' (@($flags -ceq 'link-arg=/Brepro').Count -eq 1)
    Confirm-Refusal 'reject malformed reproducible image' {
        Assert-ReproducibleLink ([byte[]](77,90))
    } 'Invalid PE image'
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
        $cargoMaps=@($mappings -clike '*=/cargo')
        Confirm-Refusal 'missing custom cargo mapping' {
            Assert-SourceMappings $sample.Replace($cargoMaps[0],'') $target
        } 'source path mappings'
        Confirm-Refusal 'duplicate prefix overrides mapping' {
            Assert-SourceMappings $sample.Replace($cargoMaps[0],$cargoMaps[1]) $target
        } 'source path mappings'
        Confirm-Refusal 'reject custom cargo root' {
            Assert-DistributionBytes $Utf8.GetBytes('X:\synthetic caches\cargo\registry')
        } 'Private path'
        Confirm-Refusal 'reject custom cargo slash root' {
            Assert-DistributionBytes ([Text.Encoding]::Unicode.GetBytes('x:/synthetic caches/cargo/registry'))
        } 'Private path'
        $env:CARGO_HOME="$Repo\.local-artifacts\sample"
        $nested=@((Get-PrivateBuildFlags $target) -split [char]31 -clike '--remap-path-prefix=*')
        $repoIndex=[array]::IndexOf($nested,"--remap-path-prefix=$Repo=/src")
        $cargoIndex=[array]::IndexOf($nested,"--remap-path-prefix=$env:CARGO_HOME=/cargo")
        Confirm-Control 'specific Cargo home overrides checkout mapping' (
            $repoIndex -ge 0 -and $cargoIndex -gt $repoIndex -and
            [array]::IndexOf($nested,"--remap-path-prefix=$target=/build") -gt $repoIndex)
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
    Confirm-Refusal 'interference' { Assert-UnchangedInput 2 } 'BLOCKED'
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

function Test-StatsContract {
    $gl='Renderer: OpenGL'
    $dx='Renderer: Direct3D 11'
    Assert-StatsBackend rank-gl @('--stats-test-opengl') @($gl)
    Assert-StatsBackend history-dx @('--stats-test-history') @($dx)
    Confirm-Refusal 'swapped Stats renderer' {
        Assert-StatsBackend rank-gl @('--stats-test-opengl') @($dx)
    } 'Mismatched Stats backend'
    Confirm-Refusal 'wrong Stats mode' {
        Assert-StatsBackend history-gl @('--stats-test') @($dx)
    } 'Mismatched Stats backend'
    Confirm-Refusal 'duplicate Stats renderer' {
        Assert-StatsBackend history-dx @('--stats-test-history') @($dx,$gl)
    } 'Mismatched Stats backend'
    $ignored='Stats ignored stale response'
    foreach ($history in $false,$true) {
        $plan=@(Get-StatsScenario $history)
        $expected=if ($history) { 12 } else { 4 }
        $label=if ($history) { 'history' } else { 'rank' }
        $lines=@(foreach ($step in $plan) {
            $step.held
            $step.pending
            if ($step.held -ceq 'History held step=7' -or (!$history -and $step -eq $plan[-1])) { $ignored; $ignored }
            $step.result
        })
        Assert-StatsTrace $plan $lines
        Confirm-Control "finite $label plan" ($plan.Count -eq $expected -and
            @($plan | Where-Object { $_.x -notin 17,42,46 -or $_.y -notin 74,93,119,138,161,180,181 }).Count -eq 0)
        Confirm-Refusal "lost $label rejection" { Assert-StatsTrace $plan @($lines -cne $ignored) } 'Incomplete or stale'
        $lines[1]='unrelated frame'
        Confirm-Refusal "missing $label loading" { Assert-StatsTrace $plan $lines } 'Missing ordered Stats transition'
    }
}

function Test-DesktopMetrics {
    $gl='Renderer: OpenGL'
    $dx='Renderer: Direct3D 11'
    $cases=0
    foreach ($group in 'pointer','second-dpi','gl','dx-events','gl-events','dx-perf','gl-perf','dx-perf2','gl-perf2') {
        foreach ($id in $DriverCases[$group].Split(' ')) {
            if ($id -cin 'discard','repair') { continue }
            $mode=if ($id -ceq 'transitions') {'active'} elseif ($group -like '*-perf*') {'continuous'} else {'idle'}
            $renderer=$dx
            if ($group.StartsWith('gl')) {
                $mode=if ($mode -ceq 'idle') {'opengl'} else {"opengl-$mode"}
                $renderer=$gl
            }
            $null=Assert-WindowScenario $group $id @('--window-test',$mode) @($renderer)
            $cases++
        }
    }
    Confirm-Control 'all window driver modes and renderers' ($cases -eq 15)
    Confirm-Refusal 'idle substituted for continuous fixture' {
        Assert-WindowScenario dx-perf zero @('--window-test','idle') @($dx)
    } 'Unexpected window mode'
    Confirm-Refusal 'wrong transition renderer' {
        Assert-WindowScenario gl-events transitions @('--window-test','opengl-active') @($dx)
    } 'Unexpected window mode'
    Confirm-Refusal 'duplicate window renderer' {
        Assert-WindowScenario gl dpi @('--window-test','opengl') @($gl,$gl)
    } 'Unexpected window mode'
    $visible='sample seconds=8.110000 wakes=1 waits=1 expired=0 redraws=2 presents=2 workers=3'
    $hidden='sample seconds=1.250000 wakes=1 waits=1 expired=0 redraws=0 presents=0 workers=2'
    $trace=@('resize zero minimized=Some(true)')*5+@($visible,$hidden)
    $a=ConvertFrom-SurfaceLine $visible
    $b=ConvertFrom-SurfaceLine $hidden
    Assert-SurfaceTrace $a $trace 1 10000 2
    Assert-SurfaceTrace $b $trace 2 10000 2
    Assert-TransitionDelivery $a $b $trace
    Confirm-Refusal 'extra transition interval' {
        Assert-SurfaceTrace $b ($trace+@($hidden)) 2 12000 2
    } 'disagrees with renderer trace'
    $b.workers=0
    Confirm-Refusal 'lost minimized worker delivery' {
        Assert-TransitionDelivery $a $b $trace
    } 'Missing worker traffic'
    $points=@(foreach ($i in 0..6) {
        @{seconds=$i*0.51;cpu=$i/64;workingSet=45000+$i;privateBytes=23000+$i}
    })
    $counts=@{seconds=3.11;presents=0;expired=0;waits=1}
    $row=Read-JsonFileAfterWrite @{
        driver='gl-events';scenario='draft';renderer='OpenGL';sha256='fixture';dpi=120;cpus=4;iconic=$false
        elapsed=$points[-1].seconds;cpuStart=0;cpuEnd=$points[-1].cpu;cpuDelta=$points[-1].cpu
        wsStart=45000;wsEnd=45006;points=$points;sample=$counts
    } "$ev/metrics.json"
    Assert-SurfaceRecord $row gl-events draft fixture $row.sample
    $row.points[-1].seconds=$row.elapsed=3.5
    Confirm-Refusal 'process interval exceeds sample' {
        Assert-SurfaceRecord $row gl-events draft fixture $row.sample
    } 'Invalid surface summary'
    $row.points[-1].seconds=$row.elapsed=$points[-1].seconds
    $line='sample seconds=3.110000 wakes=1 waits=1 expired=0 redraws=0 presents=0 workers=0'
    $trace=@($line.Replace('3.11','2.47'),$line,$line.Replace('3.11','3.12'))
    $parsed=ConvertFrom-SurfaceLine $line
    Assert-SurfaceTrace $parsed $trace 2 10500
    Confirm-Refusal 'sample from different interval' {
        Assert-SurfaceTrace $parsed $trace 3 10500
    } 'disagrees with renderer trace'
    Confirm-Refusal 'sample exceeds fixture lifetime' {
        Assert-SurfaceTrace $parsed $trace 2 2100
    } 'disagrees with renderer trace'
    Confirm-Refusal 'wrong performance renderer' {
        Assert-SurfaceRecord $row dx-events draft fixture $row.sample
    } 'Mismatched surface'
    Confirm-Refusal 'substituted renderer counts' {
        Assert-SurfaceRecord $row gl-events draft fixture @{presents=1}
    } 'Mismatched surface'
    $row.points[4].privateBytes=0
    Confirm-Refusal 'missing private bytes' {
        Assert-SurfaceRecord $row gl-events draft fixture $row.sample
    } 'Invalid surface trend'
    $row.points[4].privateBytes=23004
    $row.points[4].cpu=0
    Confirm-Refusal 'decreasing cumulative CPU' {
        Assert-SurfaceRecord $row gl-events draft fixture $row.sample
    } 'Invalid surface trend'
    $row.points[4].cpu=4/64
    $row.cpuDelta=0
    Confirm-Refusal 'incorrect process delta' {
        Assert-SurfaceRecord $row gl-events draft fixture $row.sample
    } 'Invalid surface summary'
    $present='present after_resize_ms=2.400 logical=[765.0, 560.0] framebuffer=[1.0, 1.0] workers=2'
    $record=@{observedMs=23.4;present=$present}
    Assert-PresentRecord $record @($present) 1800
    Confirm-Refusal 'unobserved present' { Assert-PresentRecord $record @('') 1800 } 'invalid observed present'
    Confirm-Refusal 'present outside runtime' { Assert-PresentRecord $record @($present) 15 } 'invalid observed present'
    $trace=@($present,'resize zero minimized=Some(true)','resize window minimized=Some(false)',$present,
        'resize zero minimized=Some(true)','resize window minimized=Some(false)',$present)
    $record.cycle=1
    $record.from=2
    Assert-PresentRecord $record $trace 1800 1
    $record.cycle=2
    Confirm-Refusal 'duplicate restore interval' { Assert-PresentRecord $record $trace 1800 2 } 'invalid observed present interval'
    $record.from=5
    Assert-PresentRecord $record $trace 1800 2
}

function Test-LaunchHandoff {
    # Script the samples in order without consulting or changing the desktop.
    $initialWindow=[IntPtr]41
    $hwnd=[IntPtr]42
    $reservation=@{foregroundPid=101;environment='HOST NATIVE'}
    $proc=@{Id=102}
    $terminal=@{window=$initialWindow; owner=101; elapsed=0}
    $fixture=@{window=$hwnd; owner=102; elapsed=25}
    $observations=[Collections.Generic.Queue[object]]::new()
    $events=[Collections.Generic.List[string]]::new()
    $requests=[Collections.Generic.List[string]]::new()
    function Request-FixtureActivation([string]$size) {
        $requests.Add($size)
        if ($size -ceq 'denied') { throw 'BLOCKED Windows handoff declined' }
    }
    function Read-LaunchForeground($timer) {
        $sample=$observations.Dequeue()
        if ($sample -is [string]) { throw $sample }
        $sample
    }
    function Write-Step([string]$message) { $events.Add($message) }
    $observations.Enqueue($terminal)
    $observations.Enqueue($fixture)
    $observations.Enqueue($terminal)
    Wait-FixtureActivation
    Confirm-Control 'one way terminal to fixture handoff' ($observations.Count -eq 1 -and
        $events.Count -eq 2 -and $events[0] -clike '*foreground=coordinator*' -and
        $events[1] -clike '*foreground=fixture*')
    $observations.Clear()
    foreach ($case in @(
        @{label='different terminal window'; sample=@{window=[IntPtr]44; owner=101; elapsed=0}}
        @{label='terminal PID changed'; sample=@{window=$initialWindow; owner=104; elapsed=0}}
        @{label='fixture handle reused'; sample=@{window=$hwnd; owner=104; elapsed=0}}
        @{label='unrelated foreground'; sample=@{window=[IntPtr]45; owner=103; elapsed=0}}
    )) {
        $observations.Enqueue($case.sample)
        Confirm-Refusal "launch $($case.label)" { Wait-FixtureActivation } 'BLOCKED unexpected foreground during launch'
    }
    $observations.Enqueue(@{window=$hwnd; owner=102; elapsed=1500})
    Confirm-Refusal 'launch after activation deadline' { Wait-FixtureActivation } 'BLOCKED fixture never activated'
    $observations.Enqueue($terminal)
    $observations.Enqueue('BLOCKED unexpected desktop input')
    $observations.Enqueue($fixture)
    Confirm-Refusal 'launch input cancels pending handoff' { Wait-FixtureActivation } 'BLOCKED unexpected desktop input'
    Confirm-Control 'no launch replay after invalidation' ($observations.Count -eq 1)
    Confirm-Control 'no activation during ordinary or invalid launch' ($requests.Count -eq 0)
    $observations.Clear()
    $late=@{window=$initialWindow; owner=101; elapsed=230}
    $observations.Enqueue($late)
    $observations.Enqueue($late)
    $observations.Enqueue($fixture)
    Wait-FixtureActivation '785x522'
    Confirm-Control 'one activation for a delayed foreground handoff' (($requests -join ',') -ceq '785x522')
    $observations.Enqueue($late)
    $observations.Enqueue($fixture)
    Wait-FixtureActivation '956x700' -Restore
    Confirm-Control 'explicit restore confirms the fixture' (($requests -join ',') -ceq '785x522,956x700')
    $observations.Enqueue($late)
    $observations.Enqueue($fixture)
    Confirm-Refusal 'denied activation ends the sequence' { Wait-FixtureActivation 'denied' } 'BLOCKED Windows handoff declined'
    Confirm-Control 'no observation replay after denied activation' ($observations.Count -eq 1 -and $requests.Count -eq 3)
    $observations.Clear()
    $observations.Enqueue($late)
    $observations.Enqueue(@{window=[IntPtr]45; owner=103; elapsed=300})
    Confirm-Refusal 'changed owner after handoff request' { Wait-FixtureActivation '785x522' } 'BLOCKED unexpected foreground'
    $reservation.environment='GUEST NATIVE'
    $observations.Enqueue($late)
    $observations.Enqueue($fixture)
    Wait-FixtureActivation '785x522'
    Confirm-Control 'no terminal handoff in guest' ($requests.Count -eq 4)

    function Assert-DesktopForeground([IntPtr]$window,[int]$ownerId) {
        if ($window -ne $expectedWindow -or $ownerId -ne $expectedPid) { throw 'BLOCKED unexpected foreground' }
    }
    $expectedWindow=$initialWindow
    $expectedPid=101
    Assert-FixtureForeground $true 6
    Confirm-Refusal 'nonactivating minimize cannot change owner' { Assert-FixtureForeground $true 7 } 'BLOCKED unexpected foreground'
    $expectedWindow=$hwnd
    $expectedPid=102
    Assert-FixtureForeground $true 7
    Assert-FixtureForeground $false 0
    Confirm-Refusal 'normal minimize requires coordinator' { Assert-FixtureForeground $true 6 } 'BLOCKED unexpected foreground'
    Confirm-Refusal 'unsolicited minimization rejected' { Assert-FixtureForeground $true 0 } 'BLOCKED unexpected minimization'
    $state=@{boundWindow=$hwnd;boundThread=[uint32]17}
    $proc=@{Id=102;HasExited=$false;SessionId=12}
    $lease=@{owner=@{session=12}}
    Assert-FixtureBinding $hwnd 17 102
    Confirm-Refusal 'fixture cannot follow another handle' { Assert-FixtureBinding 43 17 102 } 'BLOCKED fixture handle'
    Confirm-Refusal 'fixture cannot follow a replaced thread' { Assert-FixtureBinding $hwnd 18 102 } 'BLOCKED fixture thread'
    Confirm-Refusal 'fixture cannot follow another PID' { Assert-FixtureBinding $hwnd 17 104 } 'BLOCKED fixture process'
    $proc.HasExited=$true
    Confirm-Refusal 'exited window owner' { Assert-FixtureBinding $hwnd 17 102 } 'BLOCKED fixture process'
    $proc.HasExited=$false
    $proc.SessionId=13
    Confirm-Refusal 'fixture changed Windows session' { Assert-FixtureBinding $hwnd 17 102 } 'BLOCKED fixture session'
}

function Test-OwnerHandoff($record) {
    # No real desktop APIs, coordinator directory or machine-wide mutex.
    function Assert-DesktopForeground([IntPtr]$window,[int]$ownerId) {
        if (!$window -or $ownerId -ne $PID) { throw 'BLOCKED foreground' }
    }
    $root=New-OwnedDirectory "$dir/owner-test"
    $reservationPath="$root/reservation.json"
    $record=$record.Clone()
    $record.foregroundHwnd=[long]42
    $record.inputStamp=[long]311
    # Pass the enum explicitly. A string can select the useAsync Boolean overload.
    $open=[IO.FileStream]::new($reservationPath,[IO.FileMode]::CreateNew,[IO.FileAccess]::ReadWrite,
        [IO.FileShare]::Read,4096,[IO.FileOptions]::DeleteOnClose)
    try {
        $open.Write($Utf8.GetBytes((Get-Json $record)))
        $open.Flush($true)
        $snapshot=Read-DesktopReservation $root
        $reservationSeal=$snapshot.seal
        Assert-ReservationCurrent
        Assert-ReservedStart $snapshot.record 42 311
        Confirm-Control 'attended reservation readable while held' ($reservationSeal -ceq (Get-TextHash (Get-Json $record)))
        Confirm-Refusal 'coordinator changed window before start' { Assert-ReservedStart $snapshot.record 43 311 } 'BLOCKED coordinator'
        Confirm-Refusal 'coordinator observed input before start' { Assert-ReservedStart $snapshot.record 42 312 } 'BLOCKED coordinator'
        Confirm-Refusal 'active owner record cannot be replaced' {
            [IO.File]::OpenWrite($reservationPath).Dispose()
        } 'OpenWrite'
    } finally { $open.Dispose() }
    Confirm-Refusal 'closing owner withdraws reservation' { Assert-ReservationCurrent } 'BLOCKED reservation withdrawn'
    Confirm-Control 'owner cleanup leaves no permission' (!(Test-Path -LiteralPath $reservationPath))
}

function Test-ProductVersion {
    $info=@{ProductName='F1tExt'; OriginalFilename='f1t-rust.exe'; FileVersion='1.0.0'; ProductVersion='1.0.0'
        FileMajorPart=1;FileMinorPart=0;FileBuildPart=0;FilePrivatePart=0
        ProductMajorPart=1;ProductMinorPart=0;ProductBuildPart=0;ProductPrivatePart=0}
    Assert-ProductVersion $info '1.0.0'
    Confirm-Refusal 'stale Windows product version' { Assert-ProductVersion $info '1.0.1' } 'Windows product metadata'
    $info.FilePrivatePart=1
    Confirm-Refusal 'mismatched numeric file version' { Assert-ProductVersion $info '1.0.0' } 'Windows product metadata'
    $info.FilePrivatePart=0
    $info.ProductMajorPart=0
    Confirm-Refusal 'mismatched numeric product version' { Assert-ProductVersion $info '1.0.0' } 'Windows product metadata'
}

function Test-DesktopLease {
    foreach ($label in 'Stockfish Overlay','StockfishOverlay','stockfish_overlay','STOCKFISH-OVERLAY-x64',
            'SF.Overlay','chess-overlay','Godot_v4','Grind Nations','WinAppDriver','AutoHotkey64','Winium','Sikuli','') {
        if (!(Test-CompetingDesktopProcess $label)) { throw 'Missed competing or unknown process' }
    }
    Confirm-Control 'desktop competitors include Stockfish Overlay' (
        !(Test-CompetingDesktopProcess 'f1t-rust') -and !(Test-CompetingDesktopProcess 'explorer'))
    $session = [Diagnostics.Process]::GetCurrentProcess().SessionId
    $now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $record = @{schema='desktop-reservation/1'; project='F1tExt'; machine=[Environment]::MachineName
        session=[long]$session; environment='HOST NATIVE'; exclusive=$true; cooperating=$false
        foregroundPid=[long]$PID; start=$now; expires=($now+120)}
    Confirm-Refusal 'independent host confirmation required' { Assert-ReservationRecord $record $session $now } 'BLOCKED'
    $record.cooperating=$true
    Confirm-Refusal 'unbound host reservation' { Assert-ReservationRecord $record $session $now } 'BLOCKED missing or invalid'
    $record.foregroundHwnd=[long]42
    Confirm-Refusal 'missing reserved input stamp' { Assert-ReservationRecord $record $session $now } 'BLOCKED missing or invalid'
    $record.inputStamp=[long]4294967296
    Confirm-Refusal 'reserved input outside DWORD range' { Assert-ReservationRecord $record $session $now } 'BLOCKED missing or invalid'
    $record.inputStamp=[long]311
    Test-OwnerHandoff $record
    $recipient=@{schema='desktop-lease/1';project='F1tExt';agent='verify-local'
        machine=$record.machine;session=$record.session;environment=$record.environment
        start=$now;expires=$record.expires;pid=[long]42}
    Assert-VerifierLease $recipient $record 42 $now
    Confirm-Refusal 'foreground grant requires named verifier' { Assert-VerifierLease $recipient $record 43 $now } 'BLOCKED'
    Confirm-Refusal 'foreground grant rejects all processes' { Assert-VerifierLease $recipient $record -1 $now } 'BLOCKED'
    Confirm-Refusal 'foreground grant rejects expired lease' { Assert-VerifierLease $recipient $record 42 $record.expires } 'BLOCKED'
    $recipient.agent='other'
    Confirm-Refusal 'foreground grant rejects other lease' { Assert-VerifierLease $recipient $record 42 $now } 'BLOCKED'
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
    Confirm-Refusal 'no self-issued reservation' { Read-DesktopReservation $root } 'BLOCKED independent desktop reservation missing'
    $reservationPath="$root/reservation.json"
    Write-Record $reservationPath $record
    $snapshot=Read-DesktopReservation $root
    $reservationSeal=$snapshot.seal
    Confirm-Control 'single validated reservation snapshot' ($reservationSeal -ceq (Get-Sha $reservationPath) -and
        $snapshot.record.foregroundPid -eq $PID -and $snapshot.path -ceq $reservationPath)
    $name="Local\F1tExt-$($run.id)"
    $lease=Enter-DesktopLease $root $name $record
    try {
        Assert-DesktopLease $lease
        Confirm-Refusal 'exclusive lease file' { Enter-DesktopLease $root "$name-other" $record } 'BLOCKED'
        # A participant withdraws permission while names are being checked.
        # Only the private test directory and the synthetic lease are used.
        function Assert-NoDesktopCompetitor { Write-Record $reservationPath @{exclusive=$false} }
        Confirm-Refusal 'withdrawal during desktop check' { Assert-DesktopAvailable } 'BLOCKED reservation changed'
        Confirm-Refusal 'withdrawal at action boundary' { Assert-ActionAuthorization } 'BLOCKED reservation changed'
        # A later restoration must not rescue a check that started revoked.
        function Assert-NoDesktopCompetitor { Write-Record $reservationPath $record }
        Confirm-Refusal 'withdrawal before desktop check' { Assert-DesktopAvailable } 'BLOCKED reservation changed'
        Write-Record $reservationPath $record
        $lease.owner.expires=$now
        function Assert-NoDesktopCompetitor { throw 'Expired lease reached process enumeration' }
        Confirm-Refusal 'expiry before desktop check' { Assert-DesktopAvailable } 'BLOCKED lost or expired'
        Confirm-Refusal 'expired lease cannot drive input' { Assert-DesktopLease $lease } 'BLOCKED'
        Confirm-Refusal 'expiry at action boundary' { Assert-ActionAuthorization } 'BLOCKED lost or expired'
    } finally { Exit-DesktopLease $lease -Completed }
    Confirm-Control 'lease cleanup' (!(Test-Path -LiteralPath "$root/lease.json"))
    Assert-ReservationCurrent
    $record.exclusive=$false
    Write-Record $reservationPath $record
    Confirm-Refusal 'reservation revoked' { Assert-ReservationCurrent } 'BLOCKED reservation changed'
    $record.exclusive=$true
    Write-Record $reservationPath $record
    $lease=Enter-DesktopLease $root $name $record
    Exit-DesktopLease $lease
    Confirm-Control 'incomplete run keeps interruption marker by default' (Test-Path -LiteralPath "$root/lease.json")
    Confirm-Refusal 'unknown lease retained' { Enter-DesktopLease $root $name $record } 'BLOCKED'
    Confirm-Control 'lease bytes unchanged' ((Get-Sha "$root/lease.json") -ceq $lease.seal)
}

function Test-DistributionInputs {
    Confirm-Refusal 'unreviewed Rust library release' {
        Get-RustLibraryNotices @{rustc='release: 1.100.0'}
    } 'Unreviewed Rust library release'
    $docs=New-OwnedDirectory "$ev/toolchain/share/doc/rust"
    [IO.File]::WriteAllText("$docs/COPYRIGHT-library.html",'substitution')
    $rust=@{bin="$ev/toolchain/bin"; rustc=('release: 1.100.1'+[char]10+'commit-hash: 20ddd01716a87c0fcf06ae4752d85a4abc15bcdf')}
    Confirm-Refusal 'substituted Rust library notice' { Get-RustLibraryNotices $rust } 'Unexpected Rust library notice'
    $log="$ev/compiler.json"
    $lockHash=Get-Sha "$Repo/Cargo.lock"
    $record=@{reason='compiler-artifact';package_id='registry+https://github.com/rust-lang/crates.io-index#imgui@0.12.0'}
    [IO.File]::WriteAllLines($log,@((Get-Json $record),(Get-Json $record)),$Utf8)
    $digest=Get-Sha $log
    $compiled=@(Get-CompiledCrates $log $lockHash $digest)
    Confirm-Control 'one checksum per compiled registry version' ($compiled.Count -eq 1 -and
        $compiled[0].name -ceq 'imgui' -and $compiled[0].sha256 -cmatch '^[0-9A-F]{64}$')
    Confirm-Refusal 'substituted crate archive' { Read-CrateNotices $compiled[0] $log } 'checksum mismatch'
    $binding=@{name='imgui-sys';version='0.12.0';sha256=(Get-LockedChecksums $lockHash)['imgui-sys@0.12.0']}
    $credit=Get-ImGuiNotice $run.source.inputs @($binding)
    Confirm-Control 'include embedded ImGui credits' ($credit.Contains('Tristan Grimmer') -and
        $credit.Contains('Stephan Dilly') -and $credit.Contains('Sean Barrett') -and
        $credit.Contains('Permission is hereby granted') -and $credit.Contains('Attribution-ShareAlike') -and
        $credit.Contains('Wiktionary') -and !$credit.Contains([char]13))
    Confirm-Refusal 'substituted embedded notice' {
        Get-ImGuiNotice @{'native/imgui/NOTICE.txt'='0'*64} @($binding)
    } 'Unexpected embedded ImGui notice'
    $binding.compiled=$true
    $incomplete=@{source=@{dirty=$false;inputs=@{}};rust=$rust}
    Confirm-Refusal 'source staging requires embedded credits' {
        Get-StagedSources $incomplete @($binding)
    } 'Missing embedded ImGui notice'
    $binding.sha256='0'*64
    Confirm-Refusal 'unreviewed embedded components' {
        Get-ImGuiNotice $run.source.inputs @($binding)
    } 'Unreviewed embedded ImGui components'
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

function Test-SourceInventory {
    $registry='registry+https://github.com/rust-lang/crates.io-index'
    $root=@{id='project'; name='f1t-rust'; source=$null; manifest_path="$Repo\Cargo.toml"}
    $first=@{id="$registry#linked@1.0.0"; source=$registry; name='linked'; version='1.0.0'}
    $second=@{id="$registry#needed@2.0.0"; source=$registry; name='needed'; version='2.0.0'}
    $checksums=@{'linked@1.0.0'='A'*64; 'needed@2.0.0'='B'*64}
    $compiled=@(@{name='linked';version='1.0.0';sha256='A'*64})
    $nodes=@(
        @{id=$root.id; dependencies=@($first.id)}
        @{id=$first.id; dependencies=@($second.id)}
        @{id=$second.id; dependencies=@()}
    )
    $metadata=@{version=1; workspace_root=$Repo; workspace_members=@($root.id)
        packages=@($root,$second,$first); resolve=@{root=$root.id; nodes=$nodes}}
    $crates=@(Get-SourceCrates $metadata $checksums $compiled)
    Confirm-Control 'include resolution-only sources separately' ($crates.Count -eq 2 -and
        $crates[0].compiled -and $crates[0].name -ceq 'linked' -and !$crates[1].compiled -and
        $crates[1].name -ceq 'needed' -and $crates[1].sha256 -ceq ('B'*64))
    $second.source='fixture'
    Confirm-Refusal 'reject unapproved resolution source' {
        Get-SourceCrates $metadata $checksums $compiled
    } 'Unverified registry source'
    $second.source=$registry
    $bad=$checksums.Clone()
    $bad.Remove('needed@2.0.0')
    Confirm-Refusal 'reject unlocked resolution package' {
        Get-SourceCrates $metadata $bad $compiled
    } 'Unverified registry source'
    $metadata.packages=@($root,$first)
    $metadata.resolve.nodes=@($nodes[0],$nodes[1])
    Confirm-Refusal 'reject dangling resolution dependency' {
        Get-SourceCrates $metadata $checksums $compiled
    } 'Incomplete source graph'
    $metadata.packages=@($root,$second)
    $metadata.resolve.nodes=@(@{id=$root.id;dependencies=@($second.id)},$nodes[2])
    Confirm-Refusal 'reject missing compiled package' {
        Get-SourceCrates $metadata $checksums $compiled
    } 'Source graph omits or changes a compiler input'
}

function Test-SourceStaging {
    Test-SourceInventory
    $path="$ev/source-review.zip"
    $files=[ordered]@{'project/.cargo/config.toml'=$Utf8.GetBytes('test'); 'crates/a-1.0.crate'=$Utf8.GetBytes('abcd')}
    foreach ($name in '../file','project/../../file','C:/dir/file','a\b','/absolute','a//b','x/.git/HEAD','x/con.txt','a/foo.',("a/file"+[char]10)) {
        try { Assert-StageName $name }
        catch { if ($_.Exception.Message -eq 'Unsafe source name') { continue }; throw }
        throw 'Accepted unsafe source path'
    }
    Confirm-Control 'source names reject traversal and Windows aliases' $true
    Confirm-Refusal 'unqualified source staging' { Get-StagedSources @{source=@{dirty=$true}} } 'clean Core'
    Confirm-Refusal 'substituted compiler for staged library source' {
        $rust=@{rustc='release: 1.100.1'+[char]10+'commit-hash: '+('0'*40)}
        Get-StagedSources @{source=@{dirty=$false};rust=$rust}
    } 'Unreviewed Rust library release'
    Confirm-Refusal 'reject escaped path in staged metadata' {
        $manifest=Get-Json @{packages=@{freetype=@{recordedBy=@('C:\Users\example\checkout')}}}
        Write-StagedSources "$ev/unsafe-source.zip" @{'STAGING.json'=$Utf8.GetBytes($manifest)}
    } 'Private path'
    if (Test-Path -LiteralPath "$ev/unsafe-source.zip") {throw 'Created unsafe source archive'}
    # Simulate a notice edited after capture without touching any real checkout.
    & {
        $id='a'*40
        $blob='Approved text'+[char]10+[char]10
        [IO.File]::WriteAllText("$ev/NOTICE.txt",'replacement')
        function Read-Tool($program,$arguments,[switch]$KeepLineEndings) {
            if ($program -cne 'git.exe' -or !$KeepLineEndings -or
                ($arguments -join '|') -cne "--no-replace-objects|-C|$ev|cat-file|blob|${id}:NOTICE.txt") {
                throw 'Unexpected source query'
            }
            $blob
        }
        $bytes=Read-SourceText $ev $id 'NOTICE.txt'
        Confirm-Control 'staging ignores same revision notice edits' ($Utf8.GetString($bytes) -ceq $blob)
    }
    Confirm-Refusal 'untrusted native download' { Read-SourceBytes "$Repo/Cargo.lock" ('0'*128) } 'Source checksum mismatch'
    $lock=Read-SourceBytes "$Repo/Cargo.lock" (Get-Sha "$Repo/Cargo.lock")
    Confirm-Control 'source read returns checked bytes' ([Linq.Enumerable]::SequenceEqual[byte]($lock,[IO.File]::ReadAllBytes("$Repo/Cargo.lock")))
    Write-StagedSources $path $files
    Assert-StagedSources $path $files
    $files['crates/a-1.0.crate'][1]=42
    Confirm-Refusal 'substituted staged source' { Assert-StagedSources $path $files } 'Changed source archive bytes'
    $files.Remove('crates/a-1.0.crate')
    Confirm-Refusal 'unlisted staged source' { Assert-StagedSources $path $files } 'Incomplete source archive'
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
    Test-DesktopMetrics
    Test-StatsContract
    Test-DesktopLease
    Test-LaunchHandoff
    Test-ProductVersion
    Test-DistributionInputs
    Test-SourceStaging
    Test-Archive
    Assert-Source $run.source (Get-Source)
    Write-Host "$($run.controls.Count) tooling controls"
}
