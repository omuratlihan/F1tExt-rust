# One protocol across projects and sessions. A coordinator reservation is a prerequisite,
# never inferred from an idle clock, a different monitor, or an uncontended mutex.
function Assert-ReservationRecord($record,[int]$session,[long]$now) {
    if ($record -isnot [Collections.IDictionary]) { throw 'BLOCKED invalid reservation root' }
    foreach ($key in 'schema','project','machine','environment') {
        if ($record[$key] -isnot [string]) { throw 'BLOCKED reservation requires text fields' }
    }
    if ($record.schema -cne 'desktop-reservation/1' -or $record.project -cne 'F1tExt' -or
        $record.machine -cne [Environment]::MachineName -or $record.session -isnot [long] -or
        $record.session -ne $session -or $record.environment -cnotin 'GUEST NATIVE','SANDBOX','HOST NATIVE' -or
        $record.exclusive -isnot [bool] -or !$record.exclusive -or
        $record.foregroundPid -isnot [long] -or $record.foregroundPid -le 0 -or $record.foregroundPid -gt [int]::MaxValue -or
        $record.start -isnot [long] -or $record.expires -isnot [long] -or
        $record.start -gt $now -or $record.expires -le $now -or
        $record.expires -gt $record.start + 7200) { throw 'BLOCKED invalid or expired desktop reservation' }
    if ($record.environment -ceq 'HOST NATIVE' -and
        ($record.cooperating -isnot [bool] -or !$record.cooperating)) {
        throw 'BLOCKED unresolved host coordination'
    }
}

function Read-DesktopReservation([string]$directory) {
    $path = "$directory/reservation.json"
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) {
        throw 'BLOCKED independent desktop reservation missing'
    }
    Assert-PlainPath $directory
    Assert-PlainPath $path
    # Validate and seal a single snapshot. A replacement must invalidate the run.
    $bytes = [IO.File]::ReadAllBytes($path)
    $record = ConvertFrom-Json -NoEnumerate -AsHashtable -DateKind String -InputObject ($Utf8.GetString($bytes))
    Assert-ReservationRecord $record ([Diagnostics.Process]::GetCurrentProcess().SessionId) ([DateTimeOffset]::UtcNow.ToUnixTimeSeconds())
    @{record=$record; path=$path; seal=[Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))}
}

function Enter-DesktopLease([string]$directory,[string]$mutexName,$reservation) {
    Assert-PlainPath $directory
    $mutex = [Threading.Mutex]::new($false,$mutexName)
    $acquired = $false
    $stream = $null
    try {
        try { $acquired = $mutex.WaitOne(0) }
        catch [Threading.AbandonedMutexException] {
            $acquired = $true
            throw 'BLOCKED interrupted desktop owner, verify reservation again'
        }
        if (!$acquired) { throw 'BLOCKED competing desktop verifier' }
        $session = [Diagnostics.Process]::GetCurrentProcess().SessionId
        $now = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
        Assert-ReservationRecord $reservation $session $now
        $owner = [ordered]@{
            schema='desktop-lease/1'; project='F1tExt'; agent='verify-local'; pid=$PID
            session=$session; machine=[Environment]::MachineName; start=$now
            expires=$reservation.expires; environment=$reservation.environment
        }
        # A dead verifier can leave a live fixture. Persist the interruption marker
        # until a normal exit verifies cleanup, even after mutex abandonment.
        $stream = [DesktopLeaseFile]::Acquire("$directory/lease.json")
        $json = Get-Json $owner
        $stream.Write($Utf8.GetBytes($json))
        $stream.Flush($true)
        @{mutex=$mutex; stream=$stream; owner=$owner; seal=Get-TextHash $json}
    } catch {
        try { if ($stream) { $stream.Dispose() } }
        finally {
            if ($acquired) { $mutex.ReleaseMutex() }
            $mutex.Dispose()
        }
        throw "BLOCKED desktop lease unavailable. $($_.Exception.Message)"
    }
}

function Exit-DesktopLease($lease,[switch]$Completed) {
    try {
        if ($Completed) { [DesktopLeaseFile]::Complete($lease.stream) }
    }
    finally {
        try { $lease.stream.Dispose() }
        finally {
            try { $lease.mutex.ReleaseMutex() }
            finally { $lease.mutex.Dispose() }
        }
    }
}

function Assert-DesktopLease($lease) {
    if (!$lease.stream.CanWrite -or $lease.owner.pid -ne $PID -or
        $lease.owner.session -ne [Diagnostics.Process]::GetCurrentProcess().SessionId -or
        $lease.owner.machine -cne [Environment]::MachineName -or
        [DateTimeOffset]::UtcNow.ToUnixTimeSeconds() -ge $lease.owner.expires) {
        throw 'BLOCKED lost or expired desktop lease'
    }
}

function Assert-ReservationCurrent {
    try {
        Assert-PlainPath $reservationPath
        if ((Get-Sha $reservationPath) -ceq $reservationSeal) { return }
    } catch { throw 'BLOCKED reservation withdrawn' }
    throw 'BLOCKED reservation changed'
}

function Test-CompetingDesktopProcess([string]$name) {
    # Tools may have a version or architecture suffix. An interpreter with a
    # generic name cannot prove cooperation, so independent confirmation is still required.
    [string]::IsNullOrWhiteSpace($name) -or [regex]::IsMatch($name,
        '^(Godot|Grind[ ._-]*Nations|AutoHotkey|WinAppDriver|Sikuli|Winium|AutoIt|(?:SF|Chess)[ ._-]*Overlay)|Stockfish',
        'IgnoreCase,CultureInvariant')
}

function Assert-NoDesktopCompetitor {
    # Read names only. No inspection of other applications' windows, files or arguments.
    $processes = [Diagnostics.Process]::GetProcesses()
    try {
        foreach ($process in $processes) {
            if (Test-CompetingDesktopProcess $process.ProcessName) {
                throw 'BLOCKED possible competing desktop activity'
            }
        }
    } finally { foreach ($process in $processes) { $process.Dispose() } }
}

function Assert-DesktopAvailable {
    Assert-DesktopLease $lease
    Assert-ReservationCurrent
    Assert-NoDesktopCompetitor
    Assert-ReservationCurrent
    Assert-DesktopLease $lease
}

function Assert-DesktopStart {
    Assert-DesktopAvailable
    Assert-DesktopForeground $initialWindow $reservation.foregroundPid
    Assert-ActionAuthorization
}

function Assert-ActionAuthorization {
    # Recheck after enumeration, target inspection and logging, immediately
    # before the OS call. No cached polling interval applies at this boundary.
    Assert-ReservationCurrent
    Assert-DesktopLease $lease
    Assert-UnchangedInput
}

function Assert-DesktopForeground([IntPtr]$expected,[int]$ownerId) {
    [uint32]$observed=0
    if (!$expected -or [DesktopState]::GetForegroundWindow() -ne $expected -or
        ![FixtureWindow]::GetWindowThreadProcessId($expected,[ref]$observed) -or $observed -ne $ownerId) {
        throw 'BLOCKED unexpected foreground owner'
    }
}
