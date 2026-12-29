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
        ($record['cooperating'] -isnot [bool] -or !$record.cooperating)) {
        throw 'BLOCKED unresolved host coordination'
    }
    if ($record.environment -ceq 'HOST NATIVE' -or $record.Contains('foregroundHwnd') -or $record.Contains('inputStamp')) {
        if ($record['foregroundHwnd'] -isnot [long] -or !$record.foregroundHwnd -or
            $record['inputStamp'] -isnot [long] -or $record.inputStamp -le 0 -or $record.inputStamp -gt [uint32]::MaxValue) {
            throw 'BLOCKED missing or invalid window and input binding'
        }
    }
}

function Read-ReservationBytes([string]$path) {
    # A coordinator may hold the only write handle with DeleteOnClose.
    # We request read access only. Bind all validation to this one snapshot.
    Assert-PlainPath $path
    $stream=[IO.File]::Open($path,'Open','Read',([IO.FileShare]::ReadWrite -bor [IO.FileShare]::Delete))
    try {
        if ($stream.Length -lt 2 -or $stream.Length -gt 16384) { throw 'BLOCKED invalid reservation length' }
        $bytes=[byte[]]::new($stream.Length)
        $stream.ReadExactly($bytes,0,$bytes.Length)
        if ($stream.ReadByte() -ne -1) { throw 'BLOCKED reservation changed' }
        ,$bytes
    } finally { $stream.Dispose() }
}

function Read-DesktopReservation([string]$directory) {
    $path = "$directory/reservation.json"
    if (!(Test-Path -LiteralPath $path -PathType Leaf)) {
        throw 'BLOCKED independent desktop reservation missing'
    }
    Assert-PlainPath $directory
    # Validate and seal a single snapshot. A replacement must invalidate the run.
    $bytes = Read-ReservationBytes $path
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

# The helper has already pinned the process named by the human. Never infer
# a recipient from a lease file alone, even in an otherwise idle session.
function Assert-VerifierLease($owner,$record,[int]$expectedPid,[long]$now) {
    if ($owner -isnot [Collections.IDictionary] -or $expectedPid -le 0 -or
        $owner.schema -cne 'desktop-lease/1' -or
        $owner.project -cne 'F1tExt' -or $owner.agent -cne 'verify-local' -or
        $owner.environment -cne 'HOST NATIVE' -or $record.environment -cne 'HOST NATIVE' -or
        $owner.machine -cne $record.machine -or $owner.session -isnot [long] -or $owner.session -ne $record.session -or
        $owner.pid -isnot [long] -or $owner.pid -ne $expectedPid -or
        $owner.start -isnot [long] -or $owner.start -lt $record.start -or $owner.start -gt $now -or
        $owner.expires -isnot [long] -or $owner.expires -ne $record.expires -or $owner.expires -le $now) {
        throw 'BLOCKED unexpected foreground recipient or lease'
    }
}

function Assert-ReservedStart($record,[IntPtr]$window,[uint32]$stamp) {
    Assert-DesktopForeground $window $record.foregroundPid
    if ($record.Contains('foregroundHwnd')) {
        if ($record.foregroundHwnd -ne $window.ToInt64() -or !$stamp -or $record.inputStamp -ne $stamp) {
            throw 'BLOCKED coordinator foreground or input changed'
        }
    }
}

function Assert-ReservationCurrent {
    try {
        $bytes=Read-ReservationBytes $reservationPath
        if ([Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes)) -ceq $reservationSeal) { return }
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
