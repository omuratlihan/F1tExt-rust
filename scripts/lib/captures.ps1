# All fixture state is child-local. Cache cases explicitly share one fresh atlas directory.
function New-FixtureEnvironment([string]$root,[string]$appName='fixture-appdata',[string]$cache='') {
    $tmp=New-OwnedDirectory "$root/tmp"
    if (!$cache) { $cache=New-OwnedDirectory "$root/local" }
    @{APPDATA=New-OwnedDirectory "$root/$appName"; LOCALAPPDATA=$cache; TEMP=$tmp; TMP=$tmp; F1T_FIXTURE_TRACE='0'}
}

function Assert-Capture([string]$root,[string]$renderer,[string]$atlas,[string]$observation='') {
    $lines = [IO.File]::ReadAllLines("$root/stdout.log",$Utf8)
    if ("Renderer: $renderer" -cnotin $lines -or "Font atlas: $atlas" -cnotin $lines -or
        @($lines -cmatch '^OFFSCREEN/SYNTHETIC scale=1 elapsed_ms=\d+$').Count -ne 1 -or
        'Saved synthetic layout at 765x560' -cnotin $lines -or [IO.FileInfo]::new("$root/stderr.log").Length -or
        ($observation -and ($observation -cnotin $lines -or @($lines -cmatch '^Offline ').Count -ne 1))) {
        throw "Missing or inconsistent synthetic capture $root"
    }
    $ppm="$root/frame.ppm"
    $bytes=[IO.File]::ReadAllBytes((Resolve-Path $ppm))
    $header=[Text.Encoding]::ASCII.GetString($bytes,0,15)
    if($header -ne "P6`n765 560`n255`n" -or $bytes.Length -ne 1285215){throw 'bad image'}
    Add-Type -AssemblyName PresentationCore
    $rgb=[byte[]]::new(1285200)
    [Array]::Copy($bytes,15,$rgb,0,$rgb.Length)
    $bitmap=[Windows.Media.Imaging.BitmapSource]::Create(765,560,96,96,[Windows.Media.PixelFormats]::Rgb24,$null,$rgb,2295)
    $enc=[Windows.Media.Imaging.PngBitmapEncoder]::new()
    $enc.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
    $out=[IO.File]::Open("$root/frame.png",'CreateNew')
    try{$enc.Save($out)}finally{$out.Dispose()}
    Get-Sha $ppm
}

function Invoke-Capture([string]$label,[string[]]$options,[string]$atlas='built',[string]$observation='',[string]$cache='') {
    $root = New-OwnedDirectory "$ev/$driver/$label"
    $child = New-FixtureEnvironment $root -cache $cache
    $renderer = if ('--opengl' -cin $options) { 'OpenGL' } else { 'Direct3D 11' }
    Assert-Binary $core.artifact $exe
    Assert-DesktopStart
    Invoke-CommandStep $label $exe $options $root -Cwd $root -Environment $child -Seconds 45
    Assert-DesktopStart
    $hash = Assert-Capture $root $renderer $atlas $observation
    Write-Host "$driver/$label $renderer $atlas $hash"
    $hash
}

$StatsReference = 'C336C5CDBD81D7F4A2DF6843B6E9844E173D88AE09CAE2E8DF030D59143E5721'
function Test-Layouts {
    $hash = Invoke-Capture stats @('--capture-layout','frame.ppm','--no-font-cache')
    if ($hash -cne $StatsReference) { throw 'Changed reference layout. Review before updating the profile.' }
    $ack='1 simulated effects, 1 distinct snapshots, request acknowledged'
    $reject='0 simulated effects, 1 distinct snapshots, access rejected (HTTP 403)'
    $cases=[ordered]@{
        ack=$ack; confirmed='1 simulated effects, 2 distinct snapshots, confirmed by client'
        reject=$reject; unknown='1 simulated effects, 1 distinct snapshots, outcome unknown (timeout)'
        stale=$ack; instant=$reject; late=$reject; ban=$reject
        chat='1 simulated effects, 2 distinct snapshots, outcome unknown (timeout)'
    }
    foreach ($label in $cases.Keys) {
        $message="Offline $label, 16 samples, 1 write, $($cases[$label])"
        $null=Invoke-Capture $label @('--capture-automation',$label,'frame.ppm') -observation $message
        if ($label -eq 'stale' -and 'Previous session rejection ignored after new acknowledgement' -cnotin
            [IO.File]::ReadAllLines("$ev/$driver/stale/stdout.log")) { throw 'Stale rejection' }
    }
    foreach ($label in 'honor-lost','lobby-lost') {
        $message="Offline $label rendering only. No client or dispatch."
        $null=Invoke-Capture $label @('--capture-automation',$label,'frame.ppm') -observation $message
    }
}

function Test-Atlas {
    $cache = New-OwnedDirectory "$ev/$driver/shared"
    $path = "$cache/F1tRust/font-atlas-v1.bin"
    foreach ($label in 'cold','warm','checksum','short','gl') {
        $options=@('--capture-layout','frame.ppm')
        switch ($label) {
            checksum {
                $bytes=[IO.File]::ReadAllBytes($path)
                $bytes[-1]=$bytes[-1] -bxor 1
                [IO.File]::WriteAllBytes($path,$bytes)
            }
            short { [IO.File]::WriteAllBytes($path,[byte[]](1,2,3)) }
            gl { $options+='--opengl' }
        }
        $atlas=if ($label -in 'warm','gl') { 'cached' } else { 'built' }
        $hash=Invoke-Capture $label $options $atlas -cache $cache
        if ($label -eq 'cold') { $base=Get-Sha $path }
        if ((Get-Sha $path) -cne $base -or $hash -cne $StatsReference) {
            throw 'Atlas restoration or rendering changed'
        }
    }
}

function Test-Guards([string]$type) {
    $cases = switch ($type) {
        counter {
            $message='Run --counter-test alone'
            '--counter-test typo','--counter-test --window-test idle','--counter-test --patch-test'
        }
        window {
            $message='Use --window-test'
            '--window-test','--window-test typo','--window-test idle --bot-test'
        }
        capture {
            $message='Use --capture-state-test'
            '--capture-state-test','--capture-state-test typo','--capture-state-test off --bot-test'
        }
        preferences {
            $message='Run the preferences fixture alone'
            '--preferences-test','--preferences-test-opengl','--preferences-test-opengl typo',
                '--preferences-test --preferences-test-opengl'
        }
        default { throw 'Unexpected guard' }
    }
    $i=0
    foreach ($case in $cases) {
        $i++
        $label="reject-$type-$i"
        $root=New-OwnedDirectory "$ev/$driver/$label"
        $appName = if ($type -eq 'preferences' -and $i -ge 3) { 'fixture-appdata' } else { 'isolated' }
        $child=New-FixtureEnvironment $root $appName
        Assert-DesktopStart
        Invoke-CommandStep $label $exe ($case.Split(' ')) $root -Cwd $root -Environment $child -Expected 1 -Seconds 7
        Assert-DesktopStart
        if (![IO.File]::ReadAllText("$root/stderr.log").Contains($message) -or
            (Get-ChildItem -LiteralPath $child.APPDATA,$child.LOCALAPPDATA -Force)) { throw "Guard mismatch $case" }
    }
}
