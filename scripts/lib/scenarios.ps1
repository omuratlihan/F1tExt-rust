function Test-Counter {
    Invoke-Fixture 'counter' '--counter-test' '{"fixture":true}' {
     Save-FixtureFrame '0-english'
     foreach($name in '1-french','2-punctuation','3-unsupported','4-pending','5-recovered','6-cached'){
        Send-FixtureKey 13 28
        Save-FixtureFrame $name
     }
     Send-FixtureClose
     Confirm-FixtureExit
     Confirm-Original
     $logs=Get-Content "$root/stdout.log"
     $calls=@($logs | Where-Object {$_ -cmatch '^simulated GET '})
     if($calls.Count -ne 4){throw "call count $($calls.Count)"}
     $i=0
     foreach($slug in 'masteryi','kaisa','wukong','ashe'){
        $id=@(11,145,62,22)[$i]
        $i++
        $expected="simulated GET $i session=0 generation=0 game=Some(42) attempt=$i cid=$id https://lolalytics.com/lol/$slug/counters/?lane=bottom&vslane=bottom&tier=all&patch=16.24"
        if($calls[$i-1] -cne $expected){throw "unexpected GET $($calls[$i-1])"}
     }
     foreach($line in 'Renderer: Direct3D 11','step=0 selected=11 label=Master Yi','step=1 selected=11 label=Maître Yi',"step=2 selected=145 label=Kai'Sa",'step=3 selected=9999 label=New pick','delayed cid=62 attempt=3','old cid=62 rejected=true current=22','job=1 cid=11 accepted=true sent=1','job=2 cid=145 accepted=true sent=2','job=4 cid=22 accepted=true sent=4','job=5 cid=11 accepted=true sent=4'){
        if($line -cnotin $logs){throw "missing $line"}
     }
     if(@($logs | Where-Object {$_ -cmatch '^parsed cid=(11|145|22) patch=16.24 lane=bottom rows=\[51, 15, 18\]$'}).Count -ne 4){throw 'parsed rows'}
     Write-FixtureLog 'Verified 7 selections, 5 jobs, 4 simulated GETs, 1 stale rejection, 1 cache hit, 0 unsupported requests.'
    }
}

# Physical coordinates for the compact 100% fixtures. Rust replays the critical
# targets in a private ImGui context before any reserved Desktop campaign.
function Test-Bots {
    Invoke-Fixture 'bots' '--bot-test' '{"offline":true}' {
        function Select-CatalogBot([int]$index) {
            Set-FixtureClick 620 74
            Set-FixtureClick 630 (94+19*$index)
        }
        function Select-BotLevel([int]$index,[string]$name) {
            Set-FixtureClick 620 97
            if($name){ Save-FixtureFrame $name }
            Set-FixtureClick 630 (117+19*$index)
        }
        Set-FixtureClick 710 74
        Select-CatalogBot 0
        Select-BotLevel 0 'restricted'
        Save-FixtureFrame 'easy'
        Select-CatalogBot 1
        Set-FixtureClick 598 120
        Save-FixtureFrame 'switched'
        Select-CatalogBot 2
        Set-FixtureClick 620 97
        Set-FixtureClick 598 120
        Save-FixtureFrame 'empty'
        Select-CatalogBot 3
        Set-FixtureClick 620 97
        Set-FixtureClick 598 120
        Save-FixtureFrame 'missing'
        Select-CatalogBot 4
        Set-FixtureClick 620 97
        Set-FixtureClick 598 120
        Save-FixtureFrame 'invalid'
        Select-CatalogBot 0
        Select-BotLevel 1 ''
        Select-CatalogBot 1
        Save-FixtureFrame 'preserved'
        Select-CatalogBot 0
        Set-FixtureClick 598 120
        Save-FixtureFrame 'added'
        Set-FixtureClick 53 74
        Save-FixtureFrame 'obsolete'
        Set-FixtureClick 598 120
        Save-FixtureFrame 'rejected'
        Select-BotLevel 0 'reloaded'
        Set-FixtureClick 45 97
        Set-FixtureClick 598 120
        Save-FixtureFrame 'stale'
        Set-FixtureClick 710 74
        Save-FixtureFrame 'new-lobby'
        Send-FixtureClose
        Confirm-FixtureExit
        Confirm-Original
        $log=Get-Content -LiteralPath "$root/stdout.log" -Raw
        $posts=[regex]::Matches($log,'(?m)^Fixture POST (\d+) (.+)$')
        if($posts.Count -ne 1){throw "POST count $($posts.Count)"}
        $body=ConvertFrom-Json -InputObject $posts[0].Groups[2].Value
        if($body.botDifficulty -cne 'MEDIUM' -or $body.championId -ne 22 -or $body.teamId -cne '100' -or $body.position -cne 'MIDDLE' -or $body.botUuid -cne '' -or @($body.PSObject.Properties).Count -ne 5){throw 'unexpected bot payload'}
        $expected=@('Renderer: Direct3D 11','Fixture result Catalog loaded, POSTs 0','Fixture result Bot added, POSTs 1','Fixture result Bot or difficulty unavailable. Choose an advertised level., POSTs 1','Fixture result Lobby or bot list changed. Reload bots and check your selection., POSTs 1','Fixture result Catalog loaded, POSTs 1')
        foreach ($message in $expected) {if(!$log.Contains($message)){throw "Missing $message"}}
        if(([regex]::Matches($log,'Fixture result ')).Count -ne 5){throw 'Unexpected action'}
        Write-FixtureLog "Validated exact body and one total POST. No extra dispatch on disabled clicks, changed levels or retired lobby."
    }
}

function Test-CaptureStates {
    function Assert-Requests([string[]]$expected) {
      $calls=@(Get-Trace | Where-Object { $_.StartsWith("Simulated capture request ") } | ForEach-Object { $_.Substring("Simulated capture request ".Length) })
      if(($calls -join '|') -cne ($expected -join '|')){throw "Unexpected requests $($calls -join '|')"}
      Write-FixtureLog "Verified $($calls.Count) requests in order"
    }
    $on='on=true set=Ok(()) read=Ok(17)'
    $off='on=false set=Ok(()) read=Ok(0)'
    $denied='on=true set=Err(5) read=Err(87)'
    $failed='on=false set=Err(5) read=Err(87)'
    $uncertain='on=true set=Ok(()) read=Err(87)'
    $unknown='on=false set=Ok(()) read=Err(87)'
    $monitor='on=true set=Ok(()) read=Ok(1)'
    foreach($case in 'off','rejected','unavailable','removal','mismatch') {
      Invoke-Fixture "settings-$case" @('--capture-state-test',$case) '{"streamProof":false,"future":{"keep":true}}' {
        Write-FixtureLog "Argument --capture-state-test $case"
        # Exercise multiple normal redraws with input outside the control.
        foreach($pos in 200,222,244,266) {Send-FixtureMessage 512 0 (240*65536+$pos); Start-Sleep -Milliseconds 90}
        Save-FixtureFrame 'start'
        switch($case) {
          'off' {
            Assert-Requests @()
            Set-FixtureClick 12 55
            Save-FixtureFrame 'accepted'
            Set-FixtureClick 12 55
            Save-FixtureFrame 'cleared'
            $expected=@($on,$off)
          }
          'rejected' {
            Assert-Requests @($denied)
            Set-FixtureClick 12 74
            Save-FixtureFrame 'cleared'
            Set-FixtureClick 12 55
            Save-FixtureFrame 'failed-enable'
            Set-FixtureClick 250 74
            Save-FixtureFrame 'removed-while-unchecked'
            $expected=@($denied,$off,$denied,$off)
          }
          'unavailable' {
            Assert-Requests @($uncertain)
            Set-FixtureClick 12 55
            Save-FixtureFrame 'off-unverified'
            Set-FixtureClick 250 55
            $expected=@($uncertain,$unknown,$unknown)
          }
          'removal' {
            Assert-Requests @($on)
            Set-FixtureClick 12 55
            Save-FixtureFrame 'removal-failed'
            Set-FixtureClick 12 74
            Save-FixtureFrame 'explicit-retry'
            $expected=@($on,$failed,$failed)
          }
          'mismatch' {
            Assert-Requests @($monitor)
            Set-FixtureClick 12 74
            Save-FixtureFrame 'cleared'
            $expected=@($monitor,$off)
          }
        }
        Send-FixtureClose
        Confirm-FixtureExit
        Confirm-Original
        Assert-Requests $expected
        if(!(Select-String -LiteralPath "$root/stdout.log" -SimpleMatch 'Renderer: Direct3D 11') -or (Get-Item "$root/stderr.log").Length){throw 'renderer or stderr'}
      }
    }
}

function Test-Patch {
    Invoke-Fixture 'automatic' '--patch-test' '{"fixture":true}' {
     Save-FixtureFrame 'failure'
     Start-Sleep -Milliseconds 2300
     Save-FixtureFrame 'retry'
     Send-FixtureKey 13 28
     Start-Sleep -Milliseconds 250
     Save-FixtureFrame 'ready'
     Send-FixtureClose
     Confirm-FixtureExit
     Confirm-Original
    }
    Invoke-Fixture 'timed' '--patch-test' '{"fixture":true}' {
     function Write-Elapsed([string]$step){
       $ms=([datetime]::Now-$proc.StartTime).TotalMilliseconds
       Write-FixtureLog "$step elapsed since process start=$([int]$ms) ms"
     }
     Write-Elapsed 'starting click'
     $pos=57*65536+650
     Send-FixtureMessage 512 0 $pos
     Start-Sleep -Milliseconds 70
     Send-FixtureMessage 513 1 $pos
     Start-Sleep -Milliseconds 80
     Send-FixtureMessage 514 0 $pos
     Write-Elapsed 'WM_MOUSEMOVE/LBUTTONDOWN/UP 650,57'
     Start-Sleep -Milliseconds 140
     Write-Elapsed 'starting PrintWindow for retry frame'
     Save-FixtureFrame 'retry'
     Write-Elapsed 'frame complete'
     if($watch.ElapsedMilliseconds -ge 1950){throw 'BLOCKED manual retry missed automatic deadline'}
     Send-FixtureKey 13 28
     $null=Wait-Receipt 0 '^Fixture delivered patch 16\.22\.1$'
     Start-Sleep -Milliseconds 150
     Save-FixtureFrame 'ready'
     Send-FixtureClose
     Confirm-FixtureExit
     Confirm-Original
    }
}

function Test-Preferences {
    Invoke-Fixture 'preferences' '--preferences-test' '{"broken":' {
     Send-FixtureClose
     Save-FixtureFrame 'dialog'
     Send-FixtureClose
     Save-FixtureFrame 'repeat'
     Set-FixtureClick 312 344
     Save-FixtureFrame 'cancel'
     Confirm-Original
     Set-FixtureClick 73 88
     Save-FixtureFrame 'before-escape'
     Send-FixtureClose
     Send-FixtureKey 27 1
     Save-FixtureFrame 'escape'
     Confirm-Original
     Send-FixtureClose
     Set-FixtureClick 182 344
     Save-FixtureFrame 'retry-failed'
     Confirm-Original
     Set-FixtureClick 572 344
     Confirm-FixtureExit
     Confirm-Original
    }
    Invoke-Fixture 'preferences-retry' '--preferences-test' '{"future":{"keep":true},"noAdmin":false}' {
     $obstruction=(New-Item -ItemType Directory -Path "$folder/config.rust-$($proc.Id).tmp").FullName
     Set-FixtureClick 73 88
     Send-FixtureClose
     Confirm-Original
     [IO.Directory]::Delete($obstruction)
     Send-FixtureClose
     Start-Sleep -Milliseconds 750
     Confirm-Original
     Set-FixtureClick 182 344
     Confirm-FixtureExit
     $after=Get-Content -LiteralPath $cfg -Raw | ConvertFrom-Json
     if(!$after.noAdmin -or !$after.future.keep){throw 'edit or future key missing'}
     Write-FixtureLog "Saved noAdmin=$($after.noAdmin), future.keep=$($after.future.keep)"
    }
    function Test-FixtureCheckmark([string]$name){
      Save-FixtureFrame $name | Out-Host
      $frame=[Drawing.Bitmap]::new("$root/$name.png")
      $white=0
      try {
       for($x=66;$x -le 78;$x++){
        for($y=82;$y -le 95;$y++){
          if($frame.GetPixel($x,$y).GetBrightness() -gt 0.85){$white++}
        }
       }
      }finally{$frame.Dispose()}
      Write-FixtureLog "$name white pixels=$white" | Out-Host
      return $white -gt 4
    }
    Invoke-Fixture 'prefs-check' '--preferences-test' '{"broken":' {
     Send-FixtureClose
     Send-FixtureClose
     Set-FixtureClick 312 344
     if (Test-FixtureCheckmark 'initial'){throw 'initial checkbox unexpected'}
     Confirm-Original
     Set-FixtureClick 73 88
     if (!(Test-FixtureCheckmark 'edit')){
        throw 'edit not demonstrated after one click'
     }
     Send-FixtureClose
     Save-FixtureFrame 'dialog'
     Send-FixtureKey 27 1
     if (!(Test-FixtureCheckmark 'escape')){throw 'edit lost after Escape'}
     Confirm-Original
     Send-FixtureClose
     Set-FixtureClick 182 344
     Confirm-Original
     Set-FixtureClick 572 344
     Confirm-FixtureExit
     Confirm-Original
    }
    Invoke-Fixture 'writable' '--preferences-test' '{"noAdmin":false,"custom":"retained"}' {
     $obstruction=(New-Item -ItemType Directory -Path "$folder/config.rust-$($proc.Id).tmp").FullName
     Set-FixtureClick 73 88
     Confirm-FixtureWindow
     $timer=[Diagnostics.Stopwatch]::StartNew()
     Resize-Preferences 10 0 '795x522'
     Start-Sleep -Milliseconds 80
     Write-FixtureLog "Resized to $([FixtureWindow]::Size($hwnd)), posting WM_CLOSE after $($timer.ElapsedMilliseconds) ms"
     Send-FixtureClose
     [IO.Directory]::Delete($obstruction)
     Confirm-FixtureWindow
     Resize-Preferences -10 0 '785x522'
     Write-FixtureLog "Obstruction removed, resized while pending to $([FixtureWindow]::Size($hwnd))"
     Start-Sleep -Milliseconds 850
     Confirm-Original
     Send-FixtureKey 13 28
     Save-FixtureFrame 'after-enter'
     Confirm-Original
     Set-FixtureClick 312 344
     Start-Sleep -Milliseconds 800
     Save-FixtureFrame 'after-cancel'
     Confirm-Original
     $null=New-Item -ItemType Directory -Path $obstruction
     Send-FixtureClose
     Save-FixtureFrame 'before-discard'
     [IO.Directory]::Delete($obstruction)
     Write-FixtureLog 'Writable again before discard'
     Set-FixtureClick 572 344
     Confirm-FixtureExit
     Confirm-Original
    }
}

function Test-HiddenTimers {
    Invoke-Fixture 'hidden-save' '--preferences-test' '{"future":{"keep":true},"noAdmin":false}' {
      Set-FixtureClick 73 88
      Confirm-Original
      Confirm-FixtureWindow
      Resize-Preferences 40 35 '825x557'
      Write-FixtureLog "resize $([FixtureWindow]::Size($hwnd))"
      Set-WindowMinimized $true 7
      Confirm-Original
      $timer=[Diagnostics.Stopwatch]::StartNew()
      do {
        Start-Sleep -Milliseconds 100
        if(![FixtureWindow]::IsIconic($hwnd)){throw 'early restore'}
        $after=Get-Content -LiteralPath $cfg -Raw | ConvertFrom-Json -AsHashtable
      } until($after['rustWindowSize'] -or $timer.Elapsed.TotalSeconds -ge 4)
      Write-FixtureLog "minimized elapsed=$($timer.Elapsed.TotalSeconds) size=$($after.rustWindowSize) checked=$($after.noAdmin) future=$($after.future.keep)"
      if(!$after.noAdmin -or !$after.future.keep -or ($after.rustWindowSize -join ',') -ne '825,557'){throw 'autosave'}
      Send-FixtureClose
      Confirm-FixtureExit
    }
    Invoke-Fixture 'hidden-patch' '--patch-test' '{"fixture":true}' {
      Save-FixtureFrame 'failure'
      Set-WindowMinimized $true 7
      Start-Sleep -Milliseconds 2700
      if(![FixtureWindow]::IsIconic($hwnd)){throw 'early restore'}
      Write-FixtureLog 'Sending Enter while minimized'
      Send-FixtureKey 13 28
      Set-WindowMinimized $false
      Start-Sleep -Milliseconds 550
      Save-FixtureFrame 'retry'
      Send-FixtureKey 13 28
      Start-Sleep -Milliseconds 350
      Save-FixtureFrame 'ready'
      Send-FixtureClose
      Confirm-FixtureExit
      Confirm-Original
    }
    Invoke-Fixture 'hidden-recovery' '--preferences-test' '{"broken":' {
      Set-WindowMinimized $true 7
      Send-FixtureClose
      Confirm-Original
      Set-WindowMinimized $false
      Start-Sleep -Milliseconds 600
      Save-FixtureFrame 'dialog'
      Set-FixtureClick 312 344
      Save-FixtureFrame 'cancel'
      Send-FixtureClose
      Set-FixtureClick 572 344
      Confirm-FixtureExit
      Confirm-Original
    }
}

function Invoke-CloseDialog {
 $start=@(Get-Trace).Count
 Write-Step 'WM_CLOSE'
 Send-FixtureMessage 16
 $null=Wait-Receipt $start '^close pending=true exiting=false due=false'
 $null=Wait-Frame $start 'modal=true due=false '
}
function Test-PreferencesEdit([bool]$repair){
 $scale=1
 if($repair){$obstruction=(New-Item -ItemType Directory -Path "$app/F1tExt/config.rust-$($proc.Id).tmp").FullName}
 $null=Wait-Frame 0 'size=785x522 scale=1 '
 Confirm-State $false $false
 Invoke-CloseDialog
 Invoke-CloseDialog
 Invoke-Press 312 344 -AfterModal
 Confirm-Original
 Measure-Box 'initial' $false -Preference
 Invoke-Press 73 88
 Confirm-State $true $false
 Measure-Box 'edited' $true -Preference
 # Trigger the real resize debounce just before closing. Keep the dialog centered
 # on the new size and verify the pending deadline is cancelled.
 $start=@(Get-Trace).Count
 Resize-Preferences 20 20 "805x542"
 $null=Wait-Receipt $start '^frame=.*size=805x542 .*due=true'
 Invoke-CloseDialog
 Save-Step 'modal'
 Send-Escape
 Confirm-State $true $false
 Measure-Box 'escape' $true -Preference
 Confirm-Original
 Start-Sleep -Milliseconds 650
 Confirm-State $true $false
 Confirm-Original
 Write-Step 'still editing beyond original deadline'
 Invoke-CloseDialog
 if($repair){
   if([IO.Path]::GetDirectoryName($obstruction) -cne [IO.Path]::GetDirectoryName($cfg)){throw 'unsafe obstruction'}
   [IO.Directory]::Delete($obstruction)
   Write-Step 'removed empty synthetic obstruction'
   $start=@(Get-Trace).Count
   Invoke-Press 192 354 -Exit
 }else{
   $start=@(Get-Trace).Count
   Invoke-Press 582 354 -Exit
 }
 Confirm-FixtureExit
 if(!(@(Get-Trace)[$start..(@(Get-Trace).Count-1)] -cmatch '^close pending=false exiting=true due=false checked=true$')){throw 'exit receipt'}
 if($repair){
    $data=Get-Content -LiteralPath $cfg -Raw | ConvertFrom-Json
    if(!$data.noAdmin -or !$data.future.keep -or ($data.rustWindowSize -join ',') -ne '805,542'){throw 'retry lost edited value'}
    Write-Step 'Retry persisted noAdmin and unknown key, size 805x542'
 }else{
    Confirm-Original
    # One entire debounce interval plus margin to detect a late write.
    Start-Sleep -Milliseconds 650
    Confirm-Original
 }
}

function Invoke-WindowSequence {
 $scale=1.25
 $null=Wait-Frame 0 'size=956x700 scale=1.25 '
 Confirm-State $false $false
 Confirm-Point 650 500
 $start=@(Get-Trace).Count
 Set-WindowMinimized $true
 Set-WindowMinimized $false
 $null=Wait-Receipt $start '^frame=.*size=956x700 '
 Set-LocationChecked 0
 Write-Step 'restored native client'
 $i=0
 foreach($pair in @(@(0,1.25,'956x700'),@(1,1.0,'765x560'),@(2,1.25,'956x700'),@(3,1.5,'1148x840'),@(4,2.0,'1530x1120'),@(1,1.0,'765x560'))){
   $key,$scale,$size=$pair
   $i++
   if($i -eq 5){Set-LocationChecked -165}
   if($key){
    $start=@(Get-Trace).Count
    Write-Step "F$key expected scale=$scale size=$size"
    Set-Scale $key
    $null=Wait-Frame $start "size=$size scale=$scale "
   }
   if([FixtureWindow]::Size($hwnd) -ne $size){throw 'scale geometry'}
   Save-Step "step-$i-start"
   $wide,$high=$size.Split('x')
   $x=[int][math]::Round(598*$scale)
   $y=[int][math]::Round(409*$scale)
   if($i -eq 5){
      Write-Step 'negative control. release while cursor moved away'
      Invoke-Press $x $y -Displaced
      Confirm-State $false $false
      Measure-Box 'negative' $false
   }
   Invoke-Press $x $y
   $expected=$i%2 -eq 1
   Confirm-State $expected $false
   Measure-Box "step-$i-check" $expected
   Invoke-Press ([math]::Round(655*$scale)) ([math]::Round(466*$scale))
   Confirm-State $expected $true
   Save-Step "step-$i-modal"
   if($i -eq 1){Send-Escape}
   else{Invoke-Press ([math]::Round([int]$wide/2-80*$scale)) ([math]::Round([int]$high/2+83*$scale)) -AfterModal}
   Confirm-State $expected $false
   if($i -eq 5){
     Set-LocationChecked 0
     Move-Point 226 250 0 $false
     Confirm-Point 1196 818
     Measure-Box 'after-reveal' $true
   }
 }
 Save-Step 'returned'
 $raw=@(Get-Trace)
 if(@($raw -cmatch '^checked=').Count -ne 6 -or @($raw -ceq 'modal_cancel=true').Count -ne 6){throw 'toggle/cancel count'}
 Write-Step '6 checkbox transitions and 6 cancels, displaced release caused zero extra changes'
 Send-FixtureMessage 16
 Confirm-FixtureExit
}
