# Physical position replay after leave and rescaling is intentional in this case only.
function Set-TargetClick([int]$x,[int]$y) {
 $pos=$y*65536+$x
 Send-FixtureMessage 512 0 $pos
 Start-Sleep -Milliseconds 170
 Send-FixtureMessage 512 0 $pos
 Send-FixtureMessage 513 1 $pos
 Start-Sleep -Milliseconds 110
 Send-FixtureMessage 512 1 $pos
 Send-FixtureMessage 514 0 $pos
 Start-Sleep -Milliseconds 350
 Write-FixtureLog "WM_MOUSEMOVE before LBUTTONDOWN and LBUTTONUP $x,$y"
}
function Test-Pointer {
    Invoke-Fixture pointer @('--window-test','idle') '{}' {
    Set-Scale 1
    Send-FixtureMessage 512 0 (408*65536+600)
    Start-Sleep -Milliseconds 250
    Send-FixtureMessage 675
    Write-FixtureLog 'WM_MOUSEMOVE 600,408 then WM_MOUSELEAVE'
    Set-Scale 2
    Set-TargetClick 600 408
    Save-FixtureFrame 'same-pixel'
    Set-TargetClick 750 510
    Save-FixtureFrame 'correct-target'
    foreach($i in 1,2) {
      Set-TargetClick 819 582
      Save-FixtureFrame "modal-$i"
      Send-FixtureKey 27 1
      Save-FixtureFrame "escape-$i"
    }
    Send-WindowKey 5
    Start-Sleep -Milliseconds 450
    Send-WindowKey 8
    Set-TargetClick 200 200
    Send-WindowKey 9
    $from=@(Get-Trace).Count
    Send-WindowKey 5
    $null=Wait-Receipt $from '^simulated_zero=false$'
    $null=Wait-Frame $from 'size=956x700 '
    Save-FixtureFrame 'restored'
    Send-FixtureMessage 16
    Confirm-FixtureExit
    $log = @(Get-Trace)
    if (@($log -cmatch '^checked=').Count -ne 1 -or 'checked=true pointer=[600.0, 408.0]' -cnotin $log -or
        @($log -ceq 'modal_cancel=true').Count -ne 2 -or !($log -cmatch '^sample .*redraws=[1-9]\d* presents=0 ')) {
        throw 'Pointer, escape or invalid redraw'
    }
    }
}

function Start-Sample {
    $start = @(Get-Trace).Count
    Send-WindowKey 8
    $null = Wait-Receipt $start '^sampling$'
}

function Stop-Sample([int]$number) {
    $start = @(Get-Trace).Count
    Send-WindowKey 9
    $line = Wait-Receipt $start '^sample seconds='
    if (@(@(Get-Trace) -cmatch '^sample seconds=').Count -ne $number) { throw 'Unexpected sample count' }
    $sample=ConvertFrom-SurfaceLine $line
    Write-Record "$root/sample-$number.json" $sample
    $sample
}

function ConvertFrom-SurfaceLine([string]$line) {
    if ($line -cnotmatch '^sample seconds=(\d+\.\d+) wakes=(\d+) waits=(\d+) expired=(\d+) redraws=(\d+) presents=(\d+) workers=(\d+)$') {
        throw 'Missing or ambiguous sample'
    }
    [ordered]@{seconds=[double]$Matches[1]; wakes=[long]$Matches[2]; waits=[long]$Matches[3]
        expired=[long]$Matches[4]; redraws=[long]$Matches[5]; presents=[long]$Matches[6]; workers=[long]$Matches[7]}
}

function Assert-SurfaceTrace($counts,[string[]]$trace,[int]$number,[long]$runtimeMs,[int]$expected=0) {
    $lines=@($trace -cmatch '^sample seconds=')
    if (!$expected) { $expected=if ($number -eq 1) { 1 } else { 3 } }
    if ($lines.Count -ne $expected -or $counts.seconds*1000 -gt $runtimeMs+1 -or
        (Get-Json $counts) -cne (Get-Json (ConvertFrom-SurfaceLine $lines[$number-1]))) {
        throw 'Sample disagrees with renderer trace'
    }
}

# Sample only the fixture PID between the start/stop acknowledgments. The
# renderer counts include the small command overhead, the process deltas do not.
function Measure-Surface([int]$number,[int]$interval) {
    Start-Sample
    $wall=[Diagnostics.Stopwatch]::StartNew()
    $points=@(foreach ($i in 0..6) {
        if ($i) { Wait-Stable $interval }
        $proc.Refresh()
        [ordered]@{seconds=$wall.Elapsed.TotalSeconds; cpu=$proc.TotalProcessorTime.TotalSeconds
            workingSet=$proc.WorkingSet64; privateBytes=$proc.PrivateMemorySize64}
    })
    $sample=Stop-Sample $number
    $row=[ordered]@{
        driver=$driver; scenario=$caseName; renderer=$renderer; sha256=$core.artifact.sha256
        dpi=$dpi; hz=$hz; cpus=$cpuCount; iconic=[FixtureWindow]::IsIconic($hwnd)
        elapsed=$points[-1].seconds-$points[0].seconds
        cpuStart=$points[0].cpu; cpuEnd=$points[-1].cpu; cpuDelta=$points[-1].cpu-$points[0].cpu
        wsStart=$points[0].workingSet; wsEnd=$points[-1].workingSet; points=$points; sample=$sample
    }
    $file=if ($number -eq 1) { 'process' } else { "process-$number" }
    Write-Record "$root/$file.json" $row
    Write-Host (Get-Json $row)
    $row
}

function Assert-SurfaceRecord($row,[string]$group,[string]$case,[string]$hash,$counts) {
    $backend=if ($group.StartsWith('gl-')) { 'OpenGL' } else { 'Direct3D 11' }
    $minimum=if ($case -ceq 'draft') { 3 } else { 30 }
    if ($row.driver -cne $group -or $row.scenario -cne $case -or $row.sha256 -cne $hash -or
        $row.renderer -cne $backend -or $row.dpi -ne 120 -or $row.cpus -lt 1 -or
        $row.iconic -isnot [bool] -or $row.iconic -ne ($case -ceq 'mincontinuous') -or
        $row.points.Count -ne 7 -or (Get-Json $row.sample) -cne (Get-Json $counts)) {
        throw 'Mismatched surface identity or counts'
    }
    $previous=$null
    foreach ($point in $row.points) {
        foreach ($value in $point.seconds,$point.cpu,$point.workingSet,$point.privateBytes) {
            if (($value -isnot [long] -and $value -isnot [double] -and $value -isnot [int]) -or
                ![double]::IsFinite($value) -or $value -lt 0) { throw 'Invalid surface metric' }
        }
        if (!$point.workingSet -or !$point.privateBytes -or
            ($previous -and ($point.seconds -le $previous.seconds -or $point.cpu -lt $previous.cpu))) {
            throw 'Invalid surface trend'
        }
        $previous=$point
    }
    $first=$row.points[0]
    $last=$row.points[-1]
    if ($row.elapsed -ne ($last.seconds-$first.seconds) -or $row.elapsed -lt $minimum -or
        $row.cpuStart -ne $first.cpu -or $row.cpuEnd -ne $last.cpu -or $row.cpuDelta -ne ($last.cpu-$first.cpu) -or
        $row.wsStart -ne $first.workingSet -or $row.wsEnd -ne $last.workingSet -or
        $counts.seconds -lt $minimum -or $row.elapsed -gt $counts.seconds+0.001 -or $counts.presents -or $counts.expired) {
        throw 'Invalid surface summary'
    }
}

function Assert-PresentRecord($record,[string[]]$trace,[long]$runtimeMs,[int]$cycle=0) {
    if ($record.observedMs -le 0 -or $record.observedMs -gt $runtimeMs -or
        $record.present -cnotmatch '^present after_resize_ms=(\d+\.\d{3}) logical=' -or
        [double]$Matches[1] -gt $record.observedMs+1) {
        throw 'Missing or invalid observed present'
    }
    # Bind the first present to the exact startup or minimize/restore interval.
    $minimizes=0
    $hidden=$false
    for ($i=0; $i -lt $trace.Count; $i++) {
        if ($trace[$i] -cmatch '^resize .*minimized=Some\(true\)') {
            if (!$hidden) { $minimizes++ }
            $hidden=$true
            $minimizedAt=$i
        } elseif ($hidden -and $trace[$i] -cmatch '^resize .*minimized=Some\(false\)') {
            $hidden=$false
            $restoredAt=$i
        } elseif ($trace[$i] -cmatch '^present after_resize_ms=' -and $minimizes -eq $cycle) {
            if ($hidden -or $record.present -cne $trace[$i] -or ($cycle -and
                ($record.cycle -ne $cycle -or $record.from -le $minimizedAt -or $record.from -gt $restoredAt))) { break }
            return
        }
    }
    throw 'Missing or invalid observed present interval'
}

function Assert-WindowScenario([string]$group,[string]$case,[string[]]$argv,[string[]]$trace) {
    $gl=$group -ceq 'gl' -or $group.StartsWith('gl-')
    $backend=if ($gl) { 'OpenGL' } else { 'Direct3D 11' }
    $mode=switch -CaseSensitive ($case) {
        transitions { if ($gl) { 'opengl-active' } else { 'active' } }
        { $_ -cin 'mincontinuous','zero' } { if ($gl) { 'opengl-continuous' } else { 'continuous' } }
        { $_ -cin 'draft','dpi','pointer' } { if ($gl) { 'opengl' } else { 'idle' } }
        default { throw 'Unknown window case' }
    }
    $observed=@($trace -cmatch '^Renderer:')
    if ($argv.Count -ne 2 -or $argv[0] -cne '--window-test' -or $argv[1] -cne $mode -or
        $observed.Count -ne 1 -or $observed[0] -cne "Renderer: $backend") {
        throw 'Unexpected window mode or renderer'
    }
    $backend
}

function Assert-TransitionDelivery($visible,$hidden,[string[]]$trace) {
    if (!$visible.workers -or !$visible.presents -or !$hidden.workers -or $hidden.presents -or
        $hidden.expired -or $hidden.seconds -lt 1 -or @($trace -cmatch '^resize .*minimized=Some\(true\)').Count -lt 5) {
        throw 'Missing worker traffic, presentation or minimized delivery'
    }
}

function Test-Events([bool]$gl) {
    $active = if ($gl) { 'opengl-active' } else { 'active' }
    $idle = if ($gl) { 'opengl' } else { 'idle' }
    Invoke-Fixture transitions @('--window-test',$active) '{}' {
        Save-FixtureFrame 'native'
        Set-Scale 1
        Start-Sample
        $restores=[Collections.Generic.List[object]]::new()
        foreach ($i in 1..4) {
            Set-WindowMinimized $true
            Wait-Stable 800
            $restores.Add((Set-WindowMinimized $false -RestoreCycle $i))
            Wait-Stable 600
            Set-Scale (1+($i%3))
            Wait-Stable 500
        }
        Write-Record "$root/restores.json" @{restores=$restores}
        $visible = Stop-Sample 1
        Save-FixtureFrame 'restored'
        Set-WindowMinimized $true
        Start-Sample
        Wait-Stable 1250
        $hidden = Stop-Sample 2
        Send-FixtureMessage 16
        Confirm-FixtureExit
        Assert-TransitionDelivery $visible $hidden @(Get-Trace)
    }
    Invoke-Fixture draft @('--window-test',$idle) '{}' {
        Set-Scale 1
        Start-Sample
        Send-WindowKey 6
        $null = Wait-Receipt 0 '^simulated_draft_seconds=2$'
        Wait-Stable 2400
        $activeSample = Stop-Sample 1
        foreach ($number in 2,3) {
            Wait-Stable 250
            $quiet=(Measure-Surface $number 505).sample
            if ($quiet.seconds -lt 3 -or $quiet.expired -or $quiet.presents) { throw 'Unexpected visible redraw' }
        }
        Send-FixtureMessage 16
        Confirm-FixtureExit
        if ($activeSample.presents -lt 2 -or $activeSample.seconds -lt 2) { throw 'Countdown or expiry' }
    }
}

function Assert-InvalidSample($sample,$line,[double]$elapsed,[bool]$minimized) {
    if ($sample.seconds -lt 30 -or $elapsed -lt 30 -or $sample.expired -or $sample.presents -or
        !$sample.waits -or $line -cmatch '(?s)sampling.*(?:resize |simulated_zero=).*sample seconds' -or
        ($minimized -and $line -cnotmatch '(?s)minimized=Some\(true\)(?:(?!resize ).)*sampling') -or
        (!$minimized -and $line -cnotmatch '(?s)simulated_zero=true(?:(?!simulated_zero=).)*sampling')) {
        throw 'Invalid surface, timing, wait or presentation evidence'
    }
}

function Test-InvalidSurfaces([bool]$gl) {
    $modeName = if ($gl) { 'opengl-continuous' } else { 'continuous' }
    foreach ($scenario in 'mincontinuous','zero') {
        Invoke-Fixture $scenario @('--window-test',$modeName) '{}' {
            Set-Scale 1
            Wait-Stable 600
            $min = $scenario -eq 'mincontinuous'
            if ($min) { Set-WindowMinimized $true 7 }
            else {
                Send-WindowKey 5
                $null = Wait-Receipt 0 '^simulated_zero=true$'
            }
            Wait-Stable 5000
            $row=Measure-Surface 1 5025
            Confirm-FixtureWindow
            Send-FixtureMessage 16
            Confirm-FixtureExit
            Assert-InvalidSample $row.sample ((Get-Trace) -join [char]10) $row.elapsed $min
        }
    }
}

function Test-ScaleInput([bool]$gl) {
    $idle = if ($gl) { 'opengl' } else { 'idle' }
    $flag = if ($gl) { '--preferences-test-opengl' } else { '--preferences-test' }
    Invoke-Fixture dpi @('--window-test',$idle) '{}' { Invoke-WindowSequence }
    Invoke-Fixture discard @($flag) '{"broken":' { Test-PreferencesEdit $false }
    Invoke-Fixture repair @($flag) '{"future":{"keep":true},"noAdmin":false}' { Test-PreferencesEdit $true }
}
