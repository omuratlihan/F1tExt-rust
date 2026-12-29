function Assert-UnchangedInput([uint32]$observed=[DesktopState]::LastInput()) {
    if (!$observed -or $observed -ne $inputStamp) { throw 'BLOCKED unexpected desktop input' }
}

function Assert-Idle {
    if ($checkTimer.ElapsedMilliseconds -ge 250) {
        Assert-DesktopAvailable
        $checkTimer.Restart()
    } else { Assert-DesktopLease $lease }
    Assert-UnchangedInput
}

function Get-Trace {
    $file = [IO.File]::Open("$root/stdout.log",'Open','Read','ReadWrite')
    $reader = [IO.StreamReader]::new($file)
    try {
        $text = $reader.ReadToEnd()
        $text.Substring(0,$text.LastIndexOf([char]10)+1) -split '\r?\n' | Where-Object { $_ }
    }
    finally { $reader.Dispose() }
}

function Assert-FixtureBinding([IntPtr]$handle,[uint32]$thread,[uint32]$owner) {
    if (!$handle -or $handle -ne $state.boundWindow) { throw 'BLOCKED fixture handle changed' }
    if (!$thread -or $thread -ne $state.boundThread) { throw 'BLOCKED fixture thread changed' }
    if ($owner -ne $proc.Id -or $proc.HasExited) { throw 'BLOCKED fixture process changed' }
    if ($proc.SessionId -ne $lease.owner.session) { throw 'BLOCKED fixture session changed' }
}

function Get-FixtureThread {
    [uint32]$owner = 0
    $proc.Refresh()
    $thread = [FixtureWindow]::GetWindowThreadProcessId($hwnd,[ref]$owner)
    Assert-FixtureBinding $hwnd $thread $owner
    # Process.MainWindowHandle searches for the first visible unowned
    # window in Z order. A minimize can reorder it. Keep the original
    # target and read its own root, class, title and visibility every time.
    $errorCode=[FixtureWindow]::IdentityError($hwnd)
    if ($errorCode) { throw "BLOCKED fixture $errorCode" }
    if (![FixtureWindow]::IsIconic($hwnd) -and $proc.MainWindowHandle -ne $hwnd) {
        throw 'BLOCKED unexpected main window while visible'
    }
    $thread
}

function Read-LaunchForeground([Diagnostics.Stopwatch]$timer) {
    Assert-DesktopAvailable
    Assert-UnchangedInput
    $null=Get-FixtureThread
    if ([FixtureWindow]::IsIconic($hwnd)) { throw 'BLOCKED minimized during launch' }
    $window=[DesktopState]::GetForegroundWindow()
    [uint32]$owner=0
    if (!$window -or ![FixtureWindow]::GetWindowThreadProcessId($window,[ref]$owner)) {
        throw 'BLOCKED unknown foreground during launch'
    }
    Assert-ActionAuthorization
    @{window=$window; owner=$owner; elapsed=$timer.ElapsedMilliseconds}
}

function Request-FixtureActivation([string]$size) {
    Assert-DesktopAvailable
    $terminal=[Diagnostics.Process]::GetProcessById($reservation.foregroundPid)
    try {
        if ($terminal.SessionId -ne $lease.owner.session -or
            $terminal.ProcessName -notin 'WindowsTerminal','WindowsTerminalPreview','conhost') {
            throw 'BLOCKED coordinator is not the reserved terminal'
        }
    } finally { $terminal.Dispose() }
    $null=Get-FixtureThread
    Assert-ReservedStart $reservation $initialWindow ([DesktopState]::LastInput())
    Assert-ActionAuthorization
    if (![FixtureWindow]::ActivateFixture($initialWindow,$reservation.foregroundPid,
            $hwnd,$proc.Id,$inputStamp,$size)) {
        throw 'BLOCKED Windows handoff declined or target changed'
    }
}

function Wait-FixtureActivation([string]$size,[switch]$Restore) {
    # Enter only after initial visibility or an explicit restore from the
    # coordinator. A foreground loss during normal use always invalidates the run.
    $timer=[Diagnostics.Stopwatch]::StartNew()
    $waiting=$false
    $requested=$false
    $phase=if ($Restore) { 'restore' } else { 'launch' }
    try {
        while ($true) {
            $seen=Read-LaunchForeground $timer
            if ($seen.elapsed -ge 1500) { throw 'BLOCKED fixture never activated' }
            if ($seen.window -eq $hwnd -and $seen.owner -eq $proc.Id) {
                Write-Step "$phase foreground=fixture afterVisibilityMs=$($timer.ElapsedMilliseconds)"
                return
            }
            if ($seen.window -ne $initialWindow -or $seen.owner -ne $reservation.foregroundPid) {
                throw 'BLOCKED unexpected foreground during launch'
            }
            if (!$waiting) {
                Write-Step "$phase foreground=coordinator awaiting activation"
                $waiting=$true
            }
            if (!$requested -and $seen.elapsed -ge 200 -and $reservation.environment -ceq 'HOST NATIVE') {
                $requested=$true
                Write-Step "$phase requesting one terminal to fixture handoff"
                Request-FixtureActivation $size
            }
            Start-Sleep -Milliseconds 20
        }
    } catch {
        Write-Step "$phase stopped afterVisibilityMs=$($timer.ElapsedMilliseconds)"
        throw
    }
}

function Assert-FixtureForeground([bool]$iconic,[int]$minimizeCommand) {
    # SW_MINIMIZE activates the next window. SW_SHOWMINNOACTIVE leaves
    # the current foreground untouched. Never accept either one arbitrarily.
    if ($iconic -and $minimizeCommand -eq 6) {
        Assert-DesktopForeground $initialWindow $reservation.foregroundPid
    } elseif (!$iconic -or $minimizeCommand -eq 7) {
        Assert-DesktopForeground $hwnd $proc.Id
    } else { throw 'BLOCKED unexpected minimization' }
}

function Confirm-FixtureWindow {
    Assert-Idle
    $thread=Get-FixtureThread
    $iconic=[FixtureWindow]::IsIconic($hwnd)
    Assert-FixtureForeground $iconic $state.minimizeCommand
    $geometry=[DesktopState]::Check($hwnd,$thread,0,0,$false)
    if ($state.transition) {
        if ($state.scaleSizes -and [FixtureWindow]::Size($hwnd) -cnotin $state.scaleSizes) {
            throw 'BLOCKED unrecognized size during scale change'
        }
        return
    }
    $signature = "$iconic $([FixtureWindow]::Size($hwnd)) $([DesktopState]::GetForegroundWindow()) $geometry"
    if ($state.signature -and $state.signature -cne $signature) {
        throw "BLOCKED unexpected window state. Was $($state.signature) now $signature"
    }
    $state.signature = $signature
}

function Complete-Transition([string]$size,[bool]$iconic=$false) {
    $state.signature = ''
    $state.transition = $false
    Confirm-FixtureWindow
    if ([FixtureWindow]::Size($hwnd) -cne $size -or [FixtureWindow]::IsIconic($hwnd) -ne $iconic) {
        throw "BLOCKED expected $size iconic=$iconic, observed $($state.signature)"
    }
    Write-Step "stable $($state.signature)"
}

function Wait-Stable([int]$ms) {
    $timer = [Diagnostics.Stopwatch]::StartNew()
    do {
        Confirm-FixtureWindow
        Start-Sleep -Milliseconds ([math]::Clamp([int]($ms-$timer.ElapsedMilliseconds),1,100))
    } while ($timer.ElapsedMilliseconds -lt $ms)
    Confirm-FixtureWindow
}

function Send-FixtureMessage([int]$code,[int]$a=0,[long]$b=0) {
    Assert-DesktopAvailable
    if ($code -in 512,513,514) { Confirm-Point ($b -band 65535) ($b -shr 16) }
    Write-Step "message $code w=$a l=$b"
    Confirm-FixtureWindow
    Assert-ActionAuthorization
    if (![FixtureWindow]::PostMessageW($hwnd,$code,$a,$b)) { throw "Message failure $code" }
}

function Write-FixtureLog([string]$line) { Write-Step $line }

function Confirm-FixtureExit {
    if (!$proc.WaitForExit(8000)) { throw 'exit timeout' }
    if (![Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]$tasks,3000)) { throw 'log timeout' }
    Write-Step "exit=$($proc.ExitCode) stderr=$((Get-Item -LiteralPath "$root/stderr.log").Length)"
    if ($proc.ExitCode -or (Get-Item -LiteralPath "$root/stderr.log").Length) { throw 'fixture exit or stderr' }
    $state.exited = $true
}

function Set-WindowMinimized([bool]$min,[int]$cmd=6,[int]$restoreCycle=0) {
    Assert-DesktopAvailable
    Confirm-FixtureWindow
    if ([FixtureWindow]::IsIconic($hwnd) -eq $min) { throw 'BLOCKED unexpected minimize state' }
    if ($min) {
        if ($cmd -notin 6,7) { throw 'BLOCKED unknown minimize command' }
        $state.minimizeCommand=$cmd
        $state.normal = [FixtureWindow]::Size($hwnd)
    } else { $cmd=9 }
    $state.transition = $true
    if ($restoreCycle) { $from=@(Get-Trace).Count }
    Assert-ActionAuthorization
    $t = [Diagnostics.Stopwatch]::StartNew()
    if (![FixtureWindow]::ShowWindowAsync($hwnd,$cmd)) { throw "show $cmd" }
    if ($restoreCycle) {
        # Read the first post-restore frame before waiting for activation to settle.
        $present=Wait-Receipt $from '^present after_resize_ms='
        $observed=$t.Elapsed.TotalMilliseconds
        [ordered]@{cycle=$restoreCycle; from=$from; observedMs=$observed; present=$present}
    }
    while ([FixtureWindow]::IsIconic($hwnd) -ne $min) {
        Assert-Idle
        Start-Sleep -Milliseconds 25
        if ($t.Elapsed.TotalSeconds -gt 6) { throw "minimize $min" }
    }
    # Let activation and restore messages settle before freezing the next observation.
    Start-Sleep -Milliseconds 180
    if ($min) {
        Complete-Transition '0x0' $true
        Write-Step "iconic cmd=$cmd boundThread=$($state.boundThread) enumeratedMainMatches=$($proc.MainWindowHandle -eq $hwnd)"
    } else {
        if ($state.minimizeCommand -eq 6) { Wait-FixtureActivation $state.normal -Restore }
        Complete-Transition $state.normal
        $state.minimizeCommand=0
    }
}

function Set-Scale([int]$key) {
    Confirm-FixtureWindow
    $expected = @('','765x560','956x700','1148x840','1530x1120')[$key]
    $state.scaleSizes = @([FixtureWindow]::Size($hwnd),$expected)
    $state.transition = $true
    $start = @(Get-Trace).Count
    Send-WindowKey $key
    $scale = @('','1.0','1.25','1.5','2.0')[$key]
    $null = Wait-Receipt $start ('^present after_resize_ms=.*framebuffer=\['+[regex]::Escape($scale)+', ')
    $state.scaleSizes = $null
    Complete-Transition $expected
}

function Resize-Preferences([int]$dx,[int]$dy,[string]$size) {
    Assert-DesktopAvailable
    Confirm-FixtureWindow
    $state.transition=$true
    Assert-ActionAuthorization
    if (![FixtureWindow]::Resize($hwnd,$dx,$dy)) { throw 'resize' }
    $timer = [Diagnostics.Stopwatch]::StartNew()
    while ([FixtureWindow]::Size($hwnd) -ne $size) {
        Assert-Idle
        if ($timer.ElapsedMilliseconds -gt 1500) { throw "resize timeout $size" }
        Start-Sleep -Milliseconds 10
    }
    Complete-Transition $size
}

function Set-FixtureClick([int]$x,[int]$y){
  $pos=$y*65536+$x
  Send-FixtureMessage 512 0 $pos
  Start-Sleep -Milliseconds 180
  Send-FixtureMessage 513 1 $pos
  Start-Sleep -Milliseconds 125
  Send-FixtureMessage 514 0 $pos
  Start-Sleep -Milliseconds 350
  Write-FixtureLog "WM_MOUSEMOVE/LBUTTONDOWN/UP $x,$y"
}
function Send-FixtureKey([int]$key,[int]$scan){
  Send-FixtureMessage 256 $key ($scan*65536+1)
  Start-Sleep -Milliseconds 130
  Send-FixtureMessage 257 $key ($scan*65536+3221225473)
  Start-Sleep -Milliseconds 350
  Write-FixtureLog "WM_KEYDOWN/UP $key"
}
function Send-FixtureClose {
  Send-FixtureMessage 16
  Start-Sleep -Milliseconds 450
  Write-FixtureLog "WM_CLOSE"
}
function Save-FixtureFrame([string]$name){
  Assert-DesktopAvailable
  Confirm-FixtureWindow
  $rect=[FixtureWindow+RECT]::new()
  if(![FixtureWindow]::GetClientRect($hwnd,[ref]$rect)){throw 'rect'}
  Write-FixtureLog "Client rect $($rect.right)x$($rect.bottom) native=$([FixtureWindow]::Size($hwnd))"
  if($rect.right -lt 10 -or $rect.bottom -lt 10){throw "no client area"}
  $img=[Drawing.Bitmap]::new([int]$rect.right,[int]$rect.bottom,[Drawing.Imaging.PixelFormat]::Format24bppRgb)
  try{
   $g=[Drawing.Graphics]::FromImage($img)
   try {
    $dc=$g.GetHdc()
    try {
     Confirm-FixtureWindow
     Assert-ActionAuthorization
     $ok=[FixtureWindow]::PrintWindow($hwnd,$dc,3)
    } finally { $g.ReleaseHdc($dc) }
   } finally { $g.Dispose() }
   if(!$ok){throw 'PrintWindow failed'}
   Confirm-FixtureWindow
   $img.Save("$root/$name.png",[Drawing.Imaging.ImageFormat]::Png)
   Write-FixtureLog "$name.png $($img.Width)x$($img.Height) length=$((Get-Item -LiteralPath "$root/$name.png").Length)"
  } finally {$img.Dispose()}
}

function Send-WindowKey([int]$n){
 $scan=(0x3a+$n)*65536
 Send-FixtureMessage 256 (111+$n) ($scan+1)
 Send-FixtureMessage 257 (111+$n) ($scan+3221225473)
}
function Confirm-Original {
  $actual=(Get-FileHash -LiteralPath $cfg).Hash
  $bytes=[IO.File]::ReadAllBytes($cfg)
  if($actual -ne $before -or ![Linq.Enumerable]::SequenceEqual[byte]($original,$bytes) -or [IO.File]::GetLastWriteTimeUtc($cfg) -ne $stamp){throw 'Original modified'}
  Write-FixtureLog "Unchanged length=$($bytes.Length) sha256=$actual mtime=$($stamp.Ticks)"
}
function Write-Step([string]$message){
 $line="{0:HH:mm:ss.fff} +{1}ms {2}" -f [datetime]::Now,$watch.ElapsedMilliseconds,$message
 [IO.File]::AppendAllText("$root/actions.log",$line+[Environment]::NewLine)
}
function Confirm-Point([int]$x,[int]$y,[bool]$visible=$true){
 Confirm-FixtureWindow
 $size=[FixtureWindow]::Size($hwnd)
 $w,$h=$size.Split('x')
 if($visible -and ([FixtureWindow]::IsIconic($hwnd) -or ![FixtureWindow]::IsWindowVisible($hwnd) -or $x -lt 0 -or $y -lt 0 -or $x -ge [int]$w -or $y -ge [int]$h)){throw "INVALID size $size $x,$y"}
 [uint32]$owner=0
 $thread=[FixtureWindow]::GetWindowThreadProcessId($hwnd,[ref]$owner)
 if($owner -ne $proc.Id){throw 'lost owner'}
 $info=[DesktopState]::Check($hwnd,$thread,$x,$y,$visible)
 Write-Step "size=$size local=$x,$y $info"
}
function Wait-Receipt([int]$from,[string]$pattern,[int]$timeout=4500){
 $timer=[Diagnostics.Stopwatch]::StartNew()
 $drained=$false
 do{
    Assert-Idle
    $data=@(Get-Trace)
    while($from -lt $data.Length){
      $line=$data[$from];$from++
      if($line -cmatch $pattern){Write-Step "receipt $line"; return $line}
    }
    if($drained){throw "early exit $($proc.ExitCode) before $pattern"}
    if($proc.HasExited){
      if(![Threading.Tasks.Task]::WaitAll([Threading.Tasks.Task[]]$tasks,3000)){throw 'drain timeout'}
      $drained=$true
      continue
    }
    Start-Sleep -Milliseconds 12
 }while($timer.ElapsedMilliseconds -lt $timeout)
 throw "timeout $pattern, observed $($data -join ' ')"
}
function Wait-Frame([int]$from,[string]$pattern=''){
 $line=Wait-Receipt $from ("^frame=.*"+$pattern+'.*settle=0$')
 return $line
}
function Save-Step([string]$name){
 Confirm-Point 50 150 $false
 $start=$watch.ElapsedMilliseconds
 Save-FixtureFrame $name |Out-Null
 Write-Step "PrintWindow(3) $name startMs=$start frame=$(@(@(Get-Trace) -cmatch '^frame=').Count)"
}
function Send-At([int]$msg,[int]$x,[int]$y,[int]$button=0){
 Confirm-Point $x $y
 Write-Step "post WM=$msg $x,$y button=$button"
 Send-FixtureMessage $msg $button ($y*65536+$x)
}
function Move-Point([int]$x,[int]$y,[int]$held=0,[bool]$over=$true){
 $start=@(Get-Trace).Count
 Send-At 512 $x $y $held
 $null=Wait-Receipt $start "^event=move .* x=$x y=$y$"
 $logicalX=[math]::Floor($x/$scale)
 $logicalY=[math]::Floor($y/$scale)
 $frame=Wait-Frame $start " x=$logicalX y=$logicalY "
 if($frame -notmatch " down=$([bool]$held) "){throw "uncommanded button $frame"}
 if($over -and $frame -cnotmatch ' hover=true '){throw "unexpected target $frame"}
}
function Invoke-Press([int]$x,[int]$y,[switch]$Displaced,[switch]$Exit,[switch]$AfterModal){
 # Explicitly move through a different pixel when returning to the same control.
 Move-Point 204 190 0 $false
 Move-Point $x $y
 $start=@(Get-Trace).Count
 Send-At 513 $x $y 1
 $null=Wait-Receipt $start '^event=button .*down=true$'
 $pressed=Wait-Frame $start ' down=true '
 $pos=" x=$([math]::Floor($x/$scale)) y=$([math]::Floor($y/$scale)) "
 if(!$pressed.Contains($pos) -or $pressed -cnotmatch 'hover=true active=true '){throw "not active at $pos $pressed"}
 if($Displaced){Move-Point 229 191 1 $false}
 $start=@(Get-Trace).Count
 Send-At 514 $x $y
 $release=Wait-Receipt $start '^event=button .*down=false$'
 $from=[array]::IndexOf(@(Get-Trace),$release)+1
 if(!$from){throw 'missing release event index'}
 $result=Wait-Receipt $from '^frame=.* down=false '
 if($Displaced){$pos=" x=$([math]::Floor(229/$scale)) y=$([math]::Floor(191/$scale)) "}
 if(!$result.Contains($pos)){throw "release away from $pos $result"}
 if($Exit){return}
 $result=Wait-Frame $from ' down=false '
 if($AfterModal -and $result -cnotmatch ' modal=false '){throw "still pending $result"}
}
function Send-Escape {
 Confirm-Point 300 290
 $start=@(Get-Trace).Count
 Write-Step 'post WM_KEYDOWN Escape'
 Send-FixtureMessage 256 27 65537
 $null=Wait-Receipt $start '^event=escape .*down=true'
 $null=Wait-Frame $start ' escape=true .*modal=false '
 $start=@(Get-Trace).Count
 Write-Step 'post WM_KEYUP Escape'
 Send-FixtureMessage 257 27 3221291009
 $null=Wait-Receipt $start '^event=escape .*down=false'
 $null=Wait-Frame $start ' escape=false .*modal=false '
}
function Confirm-State([bool]$checked,[bool]$modal){
 $line=@(@(Get-Trace) -cmatch '^frame=')[-1]
 if($line -notmatch " checked=$checked modal=$modal due=false "){throw "semantic mismatch $line"}
 Write-Step "verified checked=$checked modal=$modal"
}
function Measure-Box([string]$name,[bool]$expected,[switch]$Preference){
 Save-Step $name
 $im=[Drawing.Bitmap]::new("$root/$name.png")
 try{
  $x0=if($Preference){66}else{[int](590*$scale)}
  $y0=if($Preference){82}else{[int](400*$scale)}
  $x1=if($Preference){79}else{[int](604*$scale)}
  $y1=if($Preference){96}else{[int](415*$scale)}
  $bright=0
  for($x=$x0;$x -lt $x1;$x++){for($y=$y0;$y -lt $y1;$y++){if($im.GetPixel($x,$y).GetBrightness() -gt 0.82){$bright++}}}
  Write-Step "ROI $name [$x0,$y0..$x1,$y1) bright=$bright expected=$expected"
  if(($bright -gt 4) -ne $expected){throw 'visible checkbox mismatch'}
 }finally{$im.Dispose()}
}
function Set-LocationChecked([int]$y){
 Assert-DesktopAvailable
 Confirm-FixtureWindow
 $oldSize=[FixtureWindow]::Size($hwnd)
 $state.transition=$true
 # SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE. Never make the fixture topmost.
 Assert-ActionAuthorization
 if(![FixtureWindow]::SetWindowPos($hwnd,[intptr]::Zero,15,$y,0,0,21)){throw 'move'}
 $timer=[Diagnostics.Stopwatch]::StartNew()
 do{
  $r=[DesktopState+Rect]::new()
  if(![DesktopState]::GetWindowRect($hwnd,[ref]$r)){throw 'rect'}
  if($r.t -eq $y -and $r.l -eq 15){break}
  if($timer.ElapsedMilliseconds -gt 1800){throw "unexpected position $($r.l),$($r.t)"}
  Start-Sleep -Milliseconds 10
 }while($true)
 Complete-Transition $oldSize
 Confirm-Point 25 150
}

function Confirm-OrderedInput {
    $posted = foreach ($line in Get-Content -LiteralPath "$root/actions.log") {
        if ($caseName -in 'dpi','discard','repair' -and $line -match 'post WM=512 (\d+,\d+) ') { "move $($Matches[1])" }
        if ($line -match 'message 513 ') { 'button true' }
        if ($line -match 'message 514 ') { 'button false' }
        if ($line -match 'message 256 w=27 ') { 'escape true' }
        if ($line -match 'message 257 w=27 ') { 'escape false' }
        if ($line -match 'message 256 w=13 ') { 'enter true' }
        if ($line -match 'message 257 w=13 ') { 'enter false' }
    }
    $actual = foreach ($line in Get-Trace) {
        if ($caseName -in 'dpi','discard','repair' -and $line -cmatch '^event=move us=\d+ x=(\d+) y=(\d+)$') {
            "move $($Matches[1]),$($Matches[2])"
        }
        if ($line -cmatch '^event=(button|escape|enter) us=\d+ down=(true|false)$') { "$($Matches[1]) $($Matches[2])" }
    }
    if (($posted -join ',') -cne ($actual -join ',')) { throw "Unexpected input. posted $posted received $actual" }
    Write-Step "Matched $(@($actual).Count) ordered fixture events"
}

function Invoke-Fixture([string]$caseName,[string[]]$mode,[string]$contents,[scriptblock]$actions) {
    $root = New-OwnedDirectory "$ev/$driver/$caseName"
    $child = New-FixtureEnvironment $root
    $app = $child.APPDATA
    $folder = New-OwnedDirectory "$app/F1tExt"
    $cfg = "$folder/config.JSON"
    $original = $Utf8.GetBytes($contents)
    [IO.File]::WriteAllBytes($cfg,$original)
    $stamp = [IO.File]::GetLastWriteTimeUtc($cfg)
    $before = Get-Sha $cfg
    $windowTest = $mode[0] -ceq '--window-test'
    $prefs = $mode[0] -like '--preferences-test*'
    $trace = $prefs -or ($windowTest -and $caseName -in 'dpi','pointer') -or $driver -ceq 'stats-delivery'
    if ($trace) { $child.F1T_FIXTURE_TRACE='1' }
    $renderer = if ($mode -like '*opengl*') { 'OpenGL' } else { 'Direct3D 11' }
    $state = @{transition=$true; exited=$false; scaleSizes=$null; minimizeCommand=0}
    Assert-Binary $core.artifact $exe
    Invoke-CommandStep $caseName $exe $mode $root -Cwd $root -Environment $child -Seconds 90 -BeforeStart { Assert-DesktopStart } -Interact {
        do {
            Assert-Idle
            $proc.Refresh()
            if ($proc.HasExited) { throw "Early exit $caseName $($proc.ExitCode)" }
            $hwnd = $proc.MainWindowHandle
            if ($hwnd -and $proc.MainWindowTitle -ceq 'F1tExt R' -and [FixtureWindow]::IsWindowVisible($hwnd)) { break }
            if ($watch.Elapsed.TotalSeconds -gt 20) { throw 'BLOCKED owned visible fixture unavailable' }
            Start-Sleep -Milliseconds 30
        } while ($true)
        [uint32]$initialOwner=0
        $state.boundWindow=$hwnd
        $state.boundThread=[FixtureWindow]::GetWindowThreadProcessId($hwnd,[ref]$initialOwner)
        Assert-FixtureBinding $hwnd $state.boundThread $initialOwner
        $size=if ($windowTest) { '956x700' } elseif ($mode[0] -ceq '--bot-test') { '765x560' } else { '785x522' }
        Wait-FixtureActivation $size
        Confirm-FixtureWindow
        $null = Wait-Receipt 0 "^Renderer: $renderer$" 10000
        $dpi = [FixtureWindow]::GetDpiForWindow($hwnd)
        $dc = [FixtureWindow]::GetDC($hwnd)
        try { $hz=[FixtureWindow]::GetDeviceCaps($dc,116) } finally { $null=[FixtureWindow]::ReleaseDC($hwnd,$dc) }
        $cpuCount = [FixtureWindow]::GetActiveProcessorCount(65535)
        Write-Step "PID=$($proc.Id) hwnd=$hwnd dpi=$dpi hz=$hz CPUs=$cpuCount sha256=$($core.artifact.sha256)"
        if ($dpi -ne 120) { throw 'BLOCKED reviewed desktop profile needs native 125%' }
        if ($windowTest) {
            $present = Wait-Receipt 0 '^present after_resize_ms='
            # Upper bound includes driver setup and polling. This is the offline
            # fixture, with its own cache and no connection to a game client.
            Write-Record "$root/startup.json" ([ordered]@{observedMs=$watch.Elapsed.TotalMilliseconds
                present=$present; renderer=$renderer; dpi=$dpi; sha256=$core.artifact.sha256})
        } else {
            if ($prefs) { $null=Wait-Frame 0 'size=785x522 scale=1 ' }
            if ($mode[0] -ceq '--patch-test') { $null=Wait-Receipt 0 '^Fixture rejected the first patch request$' }
            Start-Sleep -Milliseconds 300
        }
        Complete-Transition $size
        Set-LocationChecked 0
        & $actions
        if (!$state.exited) { throw "Missing exit check $caseName" }
        if ($trace) { Confirm-OrderedInput }
        if ($mode[0] -ceq '--patch-test') {
            $patch = @(Get-Trace | Where-Object { $_ -cmatch '^Fixture ' })
            if (($patch -join '|') -cne ('Fixture rejected the first patch request|Fixture delivered patch 16.22.1|' +
                'Fixture Counter request for patch 16.22')) { throw "Unexpected patch actions $patch" }
        }
        if ($windowTest) { Confirm-Original }
        Assert-Idle
    }
    Assert-DesktopStart
}
