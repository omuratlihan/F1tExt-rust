# Offline finite worker scenarios from Phase 3B. The shared fixture runner
# owns the reservation, process, message checks and child-local directories.
# The Rust in-memory test checks the compact targets before this can run.
function Get-StatsScenario([bool]$history) {
    $timeout='Client request timed out'
    if (!$history) {
        $players='First','Second','Current','Current'
        $heldErrors='','Old failure',$timeout,''
        for ($i=0; $i -lt 4; $i++) {
            $generation=[Math]::Min(3,$i+1)
            $next=[Math]::Min(3,$i+2)
            $errorText=if ($i -eq 2) { $timeout } else { '' }
            $ranks=if ($i -eq 3) { '["Solo/Duo: Gold 0 LP"]' } else { '[]' }
            $position=if ($i -eq 3) { 93 } else { 74 }
            [ordered]@{x=42;y=$position
                held='Stats held generation='+$generation+' error="'+$heldErrors[$i]+'"'
                pending='Stats frame generation='+$generation+' loading=true error="" player='+$players[$i]+'#TEST ranks=[]'
                result='Stats frame generation='+$next+' loading=false error="'+$errorText+'" player='+$players[$next-1]+'#TEST ranks='+$ranks}
        }
        return
    }
    $blank='history=Unrequested ids=[] detail=Unrequested selected=None shown=None'
    $ready='history=Ready ids=[42, 7] detail=Unrequested selected=None shown=None'
    $picked='history=Ready ids=[42, 7] detail=Ready selected=Some(42) shown=Some((1, 42))'
    # Selected ID (zero for history), Y, next generation, message, state, stale count.
    $states=@(
        @(0,119,2,'',$blank,0),
        @(0,119,2,'',$ready,0),
        @(42,161,3,'',$blank,0),
        @(0,119,3,'','history=Empty ids=[] detail=Unrequested selected=None shown=None',0),
        @(0,119,3,$timeout,'history=Failed ids=[] detail=Unrequested selected=None shown=None',0),
        @(0,138,3,'',$ready,0),
        @(42,161,3,'No match participants','history=Ready ids=[42, 7] detail=Failed selected=Some(42) shown=None',2),
        @(42,180,3,'',$picked,2),
        @(7,181,3,'','history=Ready ids=[42, 7] detail=Ready selected=Some(7) shown=Some((2, 7))',2),
        @(42,161,3,'',$picked,2),
        @(0,119,3,'','history=Ready ids=[7, 42] detail=Unrequested selected=None shown=None',2),
        @(42,181,3,'','history=Ready ids=[7, 42] detail=Ready selected=Some(42) shown=Some((2, 42))',2)
    )
    $owner=1
    $n=0
    foreach ($stateRow in $states) {
        $game,$y,$next,$message,$shown,$stale=$stateRow
        $n++
        $x=if ($game) { 17 } else { 46 }
        $ids=if ($n -eq 12) { '[7, 42]' } else { '[42, 7]' }
        $waiting=if ($game) { "history=Ready ids=$ids detail=Loading selected=Some($game) shown=None" } else { 'history=Loading ' }
        [ordered]@{x=$x;y=$y;held="History held step=$n"
            pending='History frame generation='+$owner+' loading=true error="" '+$waiting
            result='History frame generation='+$next+' loading=false error="'+$message+'" '+$shown+' stale='+$stale}
        $owner=$next
    }
}

function Assert-StatsBackend([string]$case,[string[]]$options,[string[]]$lines) {
    $flag=switch -CaseSensitive ($case) {
        'rank-dx' { '--stats-test' }
        'rank-gl' { '--stats-test-opengl' }
        'history-dx' { '--stats-test-history' }
        'history-gl' { '--stats-test-history-opengl' }
        default { throw 'Unknown Stats case' }
    }
    $renderer=if ($case.EndsWith('-gl')) { 'OpenGL' } else { 'Direct3D 11' }
    $reported=@($lines -cmatch '^Renderer:')
    if ($options.Count -ne 1 -or $options[0] -cne $flag -or
        $reported.Count -ne 1 -or $reported[0] -cne "Renderer: $renderer") {
        throw 'Mismatched Stats backend or mode'
    }
}

function Assert-StatsTrace($plan,[string[]]$lines) {
    $held=@($lines -cmatch '^(Stats|History) held ')
    $rejected='Stats ignored stale response'
    $frames=@($lines -cmatch '^(Stats|History) frame ')
    if (($held -join '|') -cne ($plan.held -join '|') -or @($lines -ceq $rejected).Count -ne 2 -or
        !$frames.Count -or $frames[-1] -cne $plan[-1].result -or @($frames -cmatch 'Silver|Old failure').Count -or
        [array]::LastIndexOf($lines,$rejected) -ge [array]::LastIndexOf($lines,$frames[-1])) {
        throw 'Incomplete or stale Stats delivery'
    }
    $from=0
    foreach ($target in $plan) {
        # A frame and the worker's hold may arrive in either order. Both must
        # precede this step's completed frame and follow the previous result.
        $done=[array]::IndexOf($lines,$target.result,$from)
        $read=[array]::IndexOf($lines,$target.held,$from)
        if ($read -lt $from -or $done -le $read -or
            !($lines[$from..($done-1)] -cmatch ('^'+[regex]::Escape($target.pending)))) {
            throw 'Missing ordered Stats transition'
        }
        $from=$done+1
    }
}

function Test-StatsDelivery {
    foreach ($history in $false,$true) {
        $test=if ($history) { 'history' } else { 'rank' }
        $plan=@(Get-StatsScenario $history)
        foreach ($backend in 'dx','gl') {
            $flag='--stats-test'
            if ($history) { $flag+='-history' }
            if ($backend -ceq 'gl') { $flag+='-opengl' }
            Invoke-Fixture "$test-$backend" @($flag) '{"fixture":true}' {
                Assert-StatsBackend $caseName $mode @(Get-Trace)
                $initial=if ($history) {
                    '^History frame generation=1 loading=false error="" history=Unrequested ids=\[\] detail=Unrequested selected=None shown=None stale=0$'
                } else { '^Stats frame generation=1 loading=false error="" player=First#TEST ranks=\[\]$' }
                $null=Wait-Receipt 0 $initial
                Wait-Stable 180
                Save-FixtureFrame '00-initial'
                if ($history) {
                    Resize-Preferences 295 128 '1080x650'
                    Wait-Stable 300
                }
                $index=0
                foreach ($expected in $plan) {
                    $index++
                    $label='{0:D2}' -f $index
                    $start=@(Get-Trace).Count
                    Set-FixtureClick $expected.x $expected.y
                    $null=Wait-Receipt $start ('^'+[regex]::Escape($expected.held)+'$')
                    $null=Wait-Receipt $start ('^'+[regex]::Escape($expected.pending))
                    Wait-Stable 180
                    Save-FixtureFrame "$label-pending"
                    $start=@(Get-Trace).Count
                    Send-FixtureKey 13 28
                    $null=Wait-Receipt $start ('^'+[regex]::Escape($expected.result)+'$')
                    Wait-Stable 180
                    Save-FixtureFrame "$label-result"
                }
                Send-FixtureMessage 16
                Confirm-FixtureExit
                Confirm-Original
                Assert-StatsTrace $plan @(Get-Trace)
            }
        }
    }
}
