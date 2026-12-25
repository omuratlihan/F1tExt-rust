. "$PSScriptRoot/captures.ps1"
. "$PSScriptRoot/lease.ps1"
. "$PSScriptRoot/interaction.ps1"
. "$PSScriptRoot/scenarios.ps1"
. "$PSScriptRoot/surfaces.ps1"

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
    $reservationPath = "$directory/reservation.json"
    if (!(Test-Path -LiteralPath $reservationPath -PathType Leaf)) {
        throw 'BLOCKED independent desktop reservation missing'
    }
    Assert-PlainPath $directory
    Assert-PlainPath $reservationPath
    $bytes = [IO.File]::ReadAllBytes($reservationPath)
    $reservationSeal = [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
    $reservation = ConvertFrom-Json -NoEnumerate -AsHashtable -DateKind String -InputObject ($Utf8.GetString($bytes))
    $lease = Enter-DesktopLease $directory 'Global\AI-Desktop-Test-Coordinator' $reservation
    $context=[intptr]::Zero
    $lock=$null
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
    } finally {
        try {
            if ($context -and ![FixtureWindow]::SetThreadDpiAwarenessContext($context)) { $run.cleanup.Add('DPI restore') }
            if ($lock) { $lock.Dispose() }
        } finally { Exit-DesktopLease $lease -Interrupted:($run.cleanup.Count -gt 0) }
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
            if ($case -in 'zero','mincontinuous') {
                $row=Read-JsonFile "$base/$driver/$case/process.json"
                Assert-InvalidSample $row.sample ([IO.File]::ReadAllText("$base/$driver/$case/stdout.log")) $row.elapsed ($case -eq 'mincontinuous')
            }
        }
    }
    $images=@(Get-ChildItem -LiteralPath $base -File -Recurse -Filter '*.png')
    if ($i -ne $desktop.steps.Count -or $images.Count -ne $desktop.images -or $desktop.images -ne 143) { throw 'Incomplete desktop evidence' }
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
