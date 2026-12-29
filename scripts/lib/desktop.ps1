. "$PSScriptRoot/captures.ps1"
. "$PSScriptRoot/lease.ps1"
. "$PSScriptRoot/interaction.ps1"
. "$PSScriptRoot/scenarios.ps1"
. "$PSScriptRoot/surfaces.ps1"
. "$PSScriptRoot/stats-scenarios.ps1"

$DriverCases = [ordered]@{
    counter='counter'
    'counter-guard'='reject-counter-1 reject-counter-2 reject-counter-3'
    regress=('stats ack confirmed reject unknown stale instant late ban chat honor-lost lobby-lost automatic timed ' +
        'preferences preferences-retry prefs-check writable bots settings-off settings-rejected settings-unavailable ' +
        'settings-removal settings-mismatch reject-capture-1 reject-capture-2 reject-capture-3')
    pointer='pointer'
    timers='hidden-save hidden-patch hidden-recovery'
    'dx-events'='transitions draft'
    'gl-events'='transitions draft'
    'second-dpi'='dpi discard repair'
    gl='dpi discard repair'
    cache='cold warm checksum short gl'
    'window-guard'='reject-window-1 reject-window-2 reject-window-3'
    'preference-guard'='reject-preferences-1 reject-preferences-2 reject-preferences-3 reject-preferences-4'
    'dx-perf'='mincontinuous zero'
    'gl-perf'='mincontinuous zero'
    'dx-perf2'='mincontinuous zero'
    'gl-perf2'='mincontinuous zero'
    'stats-delivery'='rank-dx rank-gl history-dx history-gl'
}

function Assert-DriverRecord($data,[string]$id,[string]$driver,$artifact) {
    if ($data.id -cne $id -or $data.driver -cne $driver -or $data.status -cne 'PASS' -or
        $data.sha256 -cne $artifact.sha256 -or $data.cases -cne $DriverCases[$driver] -or $data.ms -le 0) {
        throw "Missing or invalid driver observation $driver"
    }
}

function Invoke-Driver([string]$driver) {
    $group = New-OwnedDirectory "$ev/$driver"
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $start = $run.steps.Count
    $run.gates[$driver] = 'FAIL'
    Write-Host "$driver starting"
    Assert-CurrentCore $core
    Assert-Idle
    switch -Exact ($driver) {
        counter { Test-Counter }
        counter-guard { Test-Guards counter }
        regress {
            Test-Layouts
            Test-Patch
            Test-Preferences
            Test-Bots
            Test-CaptureStates
            Test-Guards capture
        }
        pointer { Test-Pointer }
        timers { Test-HiddenTimers }
        dx-events { Test-Events $false }
        gl-events { Test-Events $true }
        second-dpi { Test-ScaleInput $false }
        gl { Test-ScaleInput $true }
        cache { Test-Atlas }
        window-guard { Test-Guards window }
        preference-guard { Test-Guards preferences }
        stats-delivery { Test-StatsDelivery }
        { $_ -in 'dx-perf','gl-perf','dx-perf2','gl-perf2' } { Test-InvalidSurfaces ($driver.StartsWith('gl')) }
        default { throw "No driver $driver" }
    }
    Assert-Idle
    $observed = @($run.steps | Select-Object -Skip $start | ForEach-Object { $_.name })
    $summary = [ordered]@{id=$run.id; driver=$driver; status='PASS'; sha256=Get-Sha $exe
        cases=$observed -join ' '; ms=$clock.ElapsedMilliseconds}
    Write-Record "$group/observed.json" $summary
    Assert-DriverRecord (Read-JsonFile "$group/observed.json") $run.id $driver $core.artifact
    $run.gates[$driver]='PASS'
    Write-Host "$driver PASS $($summary.ms) ms"
}

function Assert-Reserved([bool]$reserved) {
    if (!$reserved) { throw 'BLOCKED reserve the interactive desktop and pass -DesktopReserved' }
    if (![Environment]::UserInteractive -or ![DesktopState]::Interactive()) { throw 'BLOCKED no input desktop' }
}

function Invoke-Desktop($core,[bool]$reserved) {
    $run.gates = [ordered]@{}
    foreach ($driver in $Drivers) { $run.gates[$driver]='NOT RUN' }
    $run.coreSeal = Get-Sha "$Artifacts/$($core.id)/receipt.json"
    $run.sha256 = $core.artifact.sha256
    $run.sourceDigest = $core.source.digest
    $exe = "$Artifacts/$($core.id)/candidate/f1t-rust.exe"
    $run.reserved = $reserved
    Add-Type -AssemblyName System.Drawing
    if (!('DesktopState' -as [type])) { Add-Type -Path "$PSScriptRoot/Window.cs" }
    Assert-Reserved $reserved
    $directory = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'AI-Desktop-Test-Coordinator'
    $snapshot = Read-DesktopReservation $directory
    $reservationPath = $snapshot.path
    $reservationSeal = $snapshot.seal
    $reservation = $snapshot.record
    $lease = Enter-DesktopLease $directory 'Global\AI-Desktop-Test-Coordinator' $reservation
    $context=[intptr]::Zero
    $lock=$null
    $completed=$false
    try {
        $run.environment = $lease.owner.environment
        $run.reservationSeal = $reservationSeal
        $run.lease = $lease.owner
        $initialWindow = [DesktopState]::GetForegroundWindow()
        Assert-DesktopAvailable
        Assert-DesktopForeground $initialWindow $reservation.foregroundPid
        $lock=[IO.File]::OpenRead($exe)
        $context=[FixtureWindow]::SetThreadDpiAwarenessContext(-4)
        if (!$context) { throw 'BLOCKED cannot establish physical screen coordinates' }
        $inputStamp=[DesktopState]::LastInput()
        Assert-ReservedStart $reservation $initialWindow $inputStamp
        $checkTimer=[Diagnostics.Stopwatch]::StartNew()
        if (![DesktopState]::Quiet($inputStamp,[Environment]::TickCount64)) {
            throw 'BLOCKED recent or ambiguous desktop input'
        }
        Start-Sleep -Milliseconds 1500
        foreach ($driver in $Drivers) {
            try { Invoke-Driver $driver }
            catch {
                if ($_.Exception.Message -match 'BLOCKED ') {
                    $run.gates[$driver]='BLOCKED'
                    throw "BLOCKED $driver $($_.Exception.Message)"
                }
                throw
            }
        }
        Assert-Idle
        $run.images = @(Get-ChildItem -LiteralPath $ev -File -Recurse -Filter '*.png').Count
        $run.visualReview = 'NOT RUN'
        $null = Import-Core $core.id
        if ((Get-Sha "$Artifacts/$($core.id)/receipt.json") -cne $run.coreSeal) { throw 'Core record changed' }
        Assert-DesktopEvidence $run $core
        Assert-DesktopStart
        $completed=$true
    } finally {
        try {
            if ($context -and ![FixtureWindow]::SetThreadDpiAwarenessContext($context)) { $run.cleanup.Add('DPI restore') }
            if ($lock) { $lock.Dispose() }
        } finally {
            # Cancellation can enter finally without a child cleanup error.
            Exit-DesktopLease $lease -Completed:($completed -and $run.cleanup.Count -eq 0)
        }
    }
}

function Assert-DesktopEvidence($desktop,$core) {
    $base="$Artifacts/$($desktop.id)/evidence"
    if (!$desktop.reserved -or !$desktop.reservationSeal -or $desktop.environment -cnotin 'GUEST NATIVE','SANDBOX','HOST NATIVE' -or
        $desktop.lease.environment -cne $desktop.environment -or $desktop.lease.project -cne 'F1tExt' -or
        $desktop.coreId -cne $core.id -or $desktop.sha256 -cne $core.artifact.sha256 -or
        $desktop.sourceDigest -cne $core.source.digest -or
        $desktop.coreSeal -cne (Get-Sha "$Artifacts/$($core.id)/receipt.json") -or
        ($desktop.gates.Keys -join ',') -cne ($Drivers -join ',')) { throw 'Mismatched desktop gates' }
    $i=0
    foreach ($driver in $Drivers) {
        if ($desktop.gates[$driver] -cne 'PASS') { throw "Incomplete $driver" }
        $summary=Read-JsonFile "$base/$driver/observed.json"
        Assert-DriverRecord $summary $desktop.id $driver $core.artifact
        foreach ($case in $DriverCases[$driver].Split(' ')) {
            $step=$desktop.steps[$i++]
            $expected=if ($case.StartsWith('reject-')) { 1 } else { 0 }
            if ($step.logs -cne "$driver/$case" -or $step.name -cne $case -or $step.exit -ne $expected -or
                $step.program -cne "$Artifacts/$($core.id)/candidate/f1t-rust.exe") { throw "Unexpected step $case" }
            $folder="$base/$driver/$case"
            if ($driver -ceq 'stats-delivery') {
                $history=$case.StartsWith('history-')
                $plan=@(Get-StatsScenario $history)
                $trace=[IO.File]::ReadAllLines("$folder/stdout.log")
                Assert-StatsBackend $case $step.arguments $trace
                Assert-StatsTrace $plan $trace
                if (@(Get-ChildItem -LiteralPath $folder -File -Filter '*.png').Count -ne 1+2*$plan.Count) {
                    throw "Incomplete Stats images $case"
                }
            }
            # Select required evidence by the driver plan, never by supplied argv.
            if ($case -cin 'pointer','transitions','draft','dpi','mincontinuous','zero') {
                $trace=[IO.File]::ReadAllLines("$folder/stdout.log")
                $backend=Assert-WindowScenario $driver $case $step.arguments $trace
                $startup=Read-JsonFile "$folder/startup.json"
                if ($startup.sha256 -cne $desktop.sha256 -or $startup.renderer -cne $backend -or $startup.dpi -ne 120) {
                    throw 'Unexpected startup fixture'
                }
                Assert-PresentRecord $startup $trace $step.ms
                if ($case -ceq 'transitions') {
                    $visible=Read-JsonFile "$folder/sample-1.json"
                    $hidden=Read-JsonFile "$folder/sample-2.json"
                    Assert-SurfaceTrace $visible $trace 1 $step.ms 2
                    Assert-SurfaceTrace $hidden $trace 2 $step.ms 2
                    Assert-TransitionDelivery $visible $hidden $trace
                    $restores=(Read-JsonFile "$folder/restores.json").restores
                    if ($restores.Count -ne 4) { throw 'Incomplete restore series' }
                    foreach ($n in 1..4) {
                        Assert-PresentRecord $restores[$n-1] $trace $step.ms $n
                    }
                } elseif ($case -ceq 'draft') {
                    $active=Read-JsonFile "$folder/sample-1.json"
                    Assert-SurfaceTrace $active $trace 1 $step.ms 3
                    if ($active.presents -lt 2 -or $active.seconds -lt 2 -or
                        'simulated_draft_seconds=2' -cnotin $trace) { throw 'Countdown or expiry' }
                }
            } elseif (!$expected -and $step.arguments[0] -ceq '--window-test') {
                throw 'Unexpected window fixture'
            }
            if ($case -cin 'zero','mincontinuous','draft') {
                $numbers=if ($case -ceq 'draft') { 2,3 } else { 1 }
                foreach ($number in $numbers) {
                    $file=if ($number -eq 1) { 'process' } else { "process-$number" }
                    $row=Read-JsonFile "$folder/$file.json"
                    Assert-SurfaceRecord $row $driver $case $desktop.sha256 (Read-JsonFile "$folder/sample-$number.json")
                    Assert-SurfaceTrace $row.sample $trace $number $step.ms
                    if ($number -eq 1) {
                        Assert-InvalidSample $row.sample ([IO.File]::ReadAllText("$folder/stdout.log")) $row.elapsed ($case -eq 'mincontinuous')
                    }
                }
            }
        }
    }
    $images=@(Get-ChildItem -LiteralPath $base -File -Recurse -Filter '*.png')
    # Preserve the 143 original frames and require 2 x (9 rank + 25 history).
    if ($i -ne $desktop.steps.Count -or $images.Count -ne $desktop.images -or $desktop.images -ne 211) { throw 'Incomplete desktop evidence' }
    foreach ($file in $images) {
        $bitmap=[Drawing.Bitmap]::new($file.FullName)
        try {
            if ($bitmap.Width -lt 765 -or $bitmap.Height -lt 522 -or $bitmap.RawFormat.Guid -ne [Drawing.Imaging.ImageFormat]::Png.Guid) {
                throw "Invalid image $file"
            }
        } finally { $bitmap.Dispose() }
    }
}

function Import-Desktop([string]$id) {
    $desktop=Import-Attempt $id desktop
    if (!$desktop.fullLocal -or $desktop.desktop -cne 'PASS' -or $desktop.core -cne 'PASS') { throw 'No full local acceptance' }
    $core=Import-Core $desktop.coreId
    Assert-StepRecords $desktop
    Assert-DesktopEvidence $desktop $core
    @{core=$core; desktop=$desktop}
}
