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
    if (@(@(Get-Trace) -cmatch '^sample seconds=').Count -ne $number -or
        $line -cnotmatch '^sample seconds=(\d+\.\d+) wakes=(\d+) waits=(\d+) expired=(\d+) redraws=(\d+) presents=(\d+) workers=(\d+)$') {
        throw 'Missing or ambiguous sample'
    }
    $sample = [ordered]@{seconds=[double]$Matches[1]; wakes=[long]$Matches[2]; waits=[long]$Matches[3]
        expired=[long]$Matches[4]; redraws=[long]$Matches[5]; presents=[long]$Matches[6]; workers=[long]$Matches[7]}
    Write-Record "$root/sample-$number.json" $sample
    $sample
}

function Test-Events([bool]$gl) {
    $active = if ($gl) { 'opengl-active' } else { 'active' }
    $idle = if ($gl) { 'opengl' } else { 'idle' }
    Invoke-Fixture transitions @('--window-test',$active) '{}' {
        Save-FixtureFrame 'native'
        Set-Scale 1
        Start-Sample
        foreach ($i in 1..4) {
            Set-WindowMinimized $true
            Wait-Stable 800
            Set-WindowMinimized $false
            Wait-Stable 600
            Set-Scale (1+($i%3))
            Wait-Stable 500
        }
        $visible = Stop-Sample 1
        Save-FixtureFrame 'restored'
        Set-WindowMinimized $true
        Start-Sample
        Wait-Stable 1250
        $hidden = Stop-Sample 2
        Send-FixtureMessage 16
        Confirm-FixtureExit
        if (!$visible.workers -or !$visible.presents -or !$hidden.workers -or $hidden.presents -or
            $hidden.expired -or $hidden.seconds -lt 1 -or @(@(Get-Trace) -cmatch '^resize .*minimized=Some\(true\)').Count -lt 5) {
            throw 'Missing worker traffic, presentation or minimized delivery'
        }
    }
    Invoke-Fixture draft @('--window-test',$idle) '{}' {
        Set-Scale 1
        Start-Sample
        Send-WindowKey 6
        $null = Wait-Receipt 0 '^simulated_draft_seconds=2$'
        Wait-Stable 2400
        $activeSample = Stop-Sample 1
        Wait-Stable 250
        Start-Sample
        Wait-Stable 3000
        $quiet = Stop-Sample 2
        Send-FixtureMessage 16
        Confirm-FixtureExit
        if ($activeSample.presents -lt 2 -or $activeSample.seconds -lt 2 -or
            $quiet.seconds -lt 2.95 -or $quiet.expired -or $quiet.presents) { throw 'Countdown or expiry' }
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
            $proc.Refresh()
            $ws0=$proc.WorkingSet64
            $cpu0=$proc.TotalProcessorTime.TotalSeconds
            $wall=[Diagnostics.Stopwatch]::StartNew()
            Start-Sample
            Wait-Stable 30150
            $sample=Stop-Sample 1
            $proc.Refresh()
            $cpu1=$proc.TotalProcessorTime.TotalSeconds
            $elapsed=$wall.Elapsed.TotalSeconds
            $row=[ordered]@{
                driver=$driver; scenario=$scenario; renderer=$renderer; sha256=$core.artifact.sha256
                dpi=$dpi; hz=$hz; cpus=$cpuCount; iconic=$min; elapsed=$elapsed
                cpuStart=$cpu0; cpuEnd=$cpu1; cpuDelta=$cpu1-$cpu0; wsStart=$ws0; wsEnd=$proc.WorkingSet64
                sample=$sample
            }
            Write-Record "$root/process.json" $row
            Write-Host (Get-Json $row)
            Confirm-FixtureWindow
            Send-FixtureMessage 16
            Confirm-FixtureExit
            Assert-InvalidSample $sample ((Get-Trace) -join [char]10) $elapsed $min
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
