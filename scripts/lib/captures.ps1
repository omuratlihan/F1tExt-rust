# All fixture state is child-local. Cache cases explicitly share one fresh atlas directory.
function New-FixtureEnvironment([string]$root,[string]$appName='fixture-appdata',[string]$cache='') {
    $tmp=New-OwnedDirectory "$root/tmp"
    if (!$cache) { $cache=New-OwnedDirectory "$root/local" }
    @{APPDATA=New-OwnedDirectory "$root/$appName"; LOCALAPPDATA=$cache; TEMP=$tmp; TMP=$tmp; F1T_FIXTURE_TRACE='0'}
}

function Assert-Capture([string]$root,[string]$renderer,[string]$atlas,[string]$observation='',
        [ValidateSet(100,125,150,175,200)][int]$Dpi=100,[switch]$Minimum) {
    $scale=($Dpi/100.0).ToString([Globalization.CultureInfo]::InvariantCulture)
    $timing='^OFFSCREEN/SYNTHETIC scale='+[regex]::Escape($scale)+' elapsed_ms=\d+$'
    $width=[int][Math]::Round(765*$Dpi/100,[MidpointRounding]::AwayFromZero)
    $logicalHeight=if ($Minimum) {500} else {560}
    $height=[int]($logicalHeight*$Dpi/100)
    $lines = [IO.File]::ReadAllLines("$root/stdout.log",$Utf8)
    if ("Renderer: $renderer" -cnotin $lines -or "Font atlas: $atlas" -cnotin $lines -or
        @($lines -cmatch '^Renderer:').Count -ne 1 -or @($lines -cmatch '^Font atlas:').Count -ne 1 -or
        @($lines -cmatch $timing).Count -ne 1 -or @($lines -cmatch '^OFFSCREEN/').Count -ne 1 -or
        "Saved synthetic layout at ${width}x$height" -cnotin $lines -or [IO.FileInfo]::new("$root/stderr.log").Length -or
        ($observation -and ($observation -cnotin $lines -or @($lines -cmatch '^Offline ').Count -ne 1))) {
        throw "Missing or inconsistent synthetic capture $root"
    }
    $ppm="$root/frame.ppm"
    Assert-PlainPath $ppm
    $header="P6`n$width $height`n255`n"
    $pixels=$width*$height*3
    if ([IO.FileInfo]::new($ppm).Length -ne $header.Length+$pixels) { throw 'bad image length' }
    $bytes=[IO.File]::ReadAllBytes($ppm)
    if ($bytes.Length -ne $header.Length+$pixels -or
        [Text.Encoding]::ASCII.GetString($bytes,0,$header.Length) -cne $header) { throw 'bad image header' }
    Add-Type -AssemblyName PresentationCore
    $rgb=[byte[]]::new($pixels)
    [Array]::Copy($bytes,$header.Length,$rgb,0,$pixels)
    # A full-sized solid RGB surface is also a failed readback. Check the
    # captured bytes independently of the executable and the other backend.
    for ($i=3; $i -lt $pixels; $i+=3) {
        if ($rgb[$i] -ne $rgb[0] -or $rgb[$i+1] -ne $rgb[1] -or $rgb[$i+2] -ne $rgb[2]) { break }
    }
    if ($i -ge $pixels) { throw 'Uniform capture' }
    $bitmap=[Windows.Media.Imaging.BitmapSource]::Create($width,$height,96,96,[Windows.Media.PixelFormats]::Rgb24,$null,$rgb,$width*3)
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
    Invoke-CommandStep $label $exe $options $root -Cwd $root -Environment $child -Seconds 45 -BeforeStart { Assert-DesktopStart }
    Assert-DesktopStart
    $hash = Assert-Capture $root $renderer $atlas $observation
    Write-Host "$driver/$label $renderer $atlas $hash"
    $hash
}

$StatsReference = '6FC8FA1451068FDAB76A7AE89BC3AAA8ACEDFFBEF36B6B9356EDCA8DCF370146'
function Get-AutomationExpectations {
    $ack='1 simulated effects, 1 distinct snapshots, request acknowledged'
    $reject='0 simulated effects, 1 distinct snapshots, access rejected (HTTP 403)'
    $cases=[ordered]@{
        ack=$ack; confirmed='1 simulated effects, 2 distinct snapshots, confirmed by client'
        reject=$reject; unknown='1 simulated effects, 1 distinct snapshots, outcome unknown (timeout)'
        stale=$ack; instant=$reject; late=$reject; ban=$reject
        chat='1 simulated effects, 2 distinct snapshots, outcome unknown (timeout)'
    }
    $observations=[ordered]@{}
    foreach ($label in $cases.Keys) {
        $observations[$label]="Offline $label, 16 samples, 1 write, $($cases[$label])"
    }
    foreach ($label in 'honor-lost','lobby-lost') {
        $observations[$label]="Offline $label rendering only. No client or dispatch."
    }
    $observations
}

function Test-Layouts {
    $hash = Invoke-Capture stats @('--capture-layout','frame.ppm','--no-font-cache')
    if ($hash -cne $StatsReference) { throw 'Changed reference layout. Review before updating the profile.' }
    $observations=Get-AutomationExpectations
    foreach ($label in $observations.Keys) {
        $null=Invoke-Capture $label @('--capture-automation',$label,'frame.ppm') -observation $observations[$label]
        if ($label -eq 'stale' -and 'Previous session rejection ignored after new acknowledgement' -cnotin
            [IO.File]::ReadAllLines("$ev/$driver/stale/stdout.log")) { throw 'Stale rejection' }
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
        Invoke-CommandStep $label $exe ($case.Split(' ')) $root -Cwd $root -Environment $child -Expected 1 -Seconds 7 -BeforeStart { Assert-DesktopStart }
        Assert-DesktopStart
        if (![IO.File]::ReadAllText("$root/stderr.log").Contains($message) -or
            (Get-ChildItem -LiteralPath $child.APPDATA,$child.LOCALAPPDATA -Force)) { throw "Guard mismatch $case" }
    }
}
