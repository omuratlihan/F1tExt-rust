# Fixed, input-free render cases. No command-line options can be supplied by
# the operator or an archive. This suite never qualifies a Desktop action.
function Get-OffscreenPlan {
    foreach ($repeat in 1..3) {
        foreach ($state in 'cold','warm') {
            [ordered]@{
                name="$state-$repeat"; page='layout'; dpi=100; minimum=$false; measure=$true
                atlas=if ($state -eq 'cold') {'built'} else {'cached'}
                cache=$repeat; observation=''
            }
        }
    }
    foreach ($fault in 'checksum','short') {
        [ordered]@{name=$fault;page='layout';dpi=100;minimum=$false;measure=$false;atlas='built';cache=3;observation=''}
    }
    $views='layout','history','waiting','loading','empty','failed','detail-failed','detail',
        'launch','settings','privacy','save-error','game','draft','postgame','report','builds',
        'players','player-result','profile','tools','build-review'
    foreach ($page in $views) {
        [ordered]@{name=$page;page=$page;dpi=100;minimum=$false;measure=$false;atlas='cached';cache=3;observation=''}
    }
    $expect=Get-AutomationExpectations
    foreach ($name in $expect.Keys) {
        [ordered]@{
            name="automation-$name";page="automation-$name";dpi=100;minimum=$false
            measure=$false;atlas='built';cache=3;observation=$expect[$name]
        }
    }
    foreach ($dpi in 100,125,150,175,200) {
        foreach ($page in 'layout','game','draft','settings','detail','save-error','player-result','build-review') {
            [ordered]@{
                name="minimum-$dpi-$page";page=$page;dpi=$dpi;minimum=$true
                measure=$false;atlas='cached';cache=3;observation=''
            }
        }
    }
}

function Get-OffscreenArguments($case,[ValidateSet('dx','gl')][string]$backend) {
    $options=if ($case.page.StartsWith('automation-')) {
        @('--capture-automation',$case.page.Substring(11))
    } else { @("--capture-$($case.page)") }
    $options=@($options)+@('frame.ppm',"--dpi=$($case.dpi)")
    if ($case.minimum) { $options+='--minimum' }
    if ($case.measure) { $options+='--measure' }
    if ($backend -ceq 'gl') { $options+='--opengl' }
    $options
}

function Read-RenderSample([string]$log) {
    $lines=@([IO.File]::ReadAllLines($log,$Utf8) -cmatch '^Synthetic samples')
    $pattern='^Synthetic samples ready_us=(\d+) startup_cpu_us=(\d+) submissions=120 submit_us=(\d+) redraw_cpu_us=(\d+) working_before=(\d+) working_after=(\d+) peak=(\d+)$'
    if ($lines.Count -ne 1 -or $lines[0] -cnotmatch $pattern) {throw 'Missing or malformed process sample'}
    $sample=[ordered]@{
        readyUs=[long]$Matches[1]; startupCpuUs=[long]$Matches[2]; submissions=120
        submitUs=[long]$Matches[3]; redrawCpuUs=[long]$Matches[4]
        workingBefore=[long]$Matches[5]; workingAfter=[long]$Matches[6]; peak=[long]$Matches[7]
    }
    if (!$sample.readyUs -or !$sample.submitUs -or !$sample.workingBefore -or !$sample.workingAfter -or
        $sample.peak -lt [Math]::Max($sample.workingBefore,$sample.workingAfter)) {throw 'Inconsistent process sample'}
    $sample
}

function Invoke-OffscreenMatrix($core,[string]$exe) {
    $plan=@(Get-OffscreenPlan)
    $frames=[ordered]@{}
    $mismatches=[Collections.Generic.List[string]]::new()
    $run.samples=[ordered]@{}
    $run.frames=$frames
    $run.mismatches=$mismatches
    foreach ($backend in 'dx','gl') {
        $renderer=if ($backend -ceq 'dx') {'Direct3D 11'} else {'OpenGL'}
        $base=New-OwnedDirectory "$ev/$backend"
        $caches=@{}
        foreach ($index in 1..3) { $caches[$index]=New-OwnedDirectory "$dir/$backend-cache-$index" }
        $reference=$null
        foreach ($case in $plan) {
            $name=$case.name
            $cache=$caches[$case.cache]
            $atlasFile="$cache/F1tRust/font-atlas-v1.bin"
            if ($name -in 'checksum','short') {
                Assert-PlainPath $atlasFile
                if ((Get-Sha $atlasFile) -cne $reference) { throw 'Atlas changed before corruption control' }
                $bytes=if ($name -eq 'short') { [byte[]](1,2,3) } else {
                    $contents=[IO.File]::ReadAllBytes($atlasFile)
                    $contents[-1]=$contents[-1] -bxor 1
                    ,$contents
                }
                [IO.File]::WriteAllBytes($atlasFile,$bytes)
            }
            $root=New-OwnedDirectory "$base/$name"
            $envs=New-FixtureEnvironment $root -cache $cache
            $options=@(Get-OffscreenArguments $case $backend)
            Invoke-CommandStep "$backend-$name" $exe $options $root -Cwd $root -Environment $envs -Seconds 45
            $hash=Assert-Capture $root $renderer $case.atlas $case.observation -Dpi $case.dpi -Minimum:$case.minimum
            $frames["$backend/$name"]=$hash
            if ($case.measure) {
                $run.samples["$backend/$name"]=Read-RenderSample "$root/stdout.log"
            }
            if ($name -eq 'automation-stale' -and 'Previous session rejection ignored after new acknowledgement' -cnotin
                [IO.File]::ReadAllLines("$root/stdout.log")) { throw 'Stale scenario mismatch' }
            if ($name -eq 'cold-1') { $reference=Get-Sha $atlasFile }
            if ($case.measure -or $name -in 'checksum','short','layout') {
                if ((Get-Sha $atlasFile) -cne $reference -or $hash -cne $StatsReference) {
                    throw "Atlas or Stats reference changed in $backend/$name"
                }
            }
            if ($backend -eq 'gl' -and $hash -cne $frames["dx/$name"]) { $mismatches.Add($name) }
        }
        Write-Host "$renderer completed $($plan.Count) fixed OFFSCREEN/SYNTHETIC frames"
    }
    if ($mismatches.Count -gt 0) { throw "Cross-renderer differences in $($mismatches -join ', ')" }
    Assert-Binary $core.artifact $exe
}
