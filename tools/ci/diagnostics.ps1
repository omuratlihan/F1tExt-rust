# Fixed public vocabulary. Never copy an exception message, argument, path or tool line.
function Get-SetupHint([string]$text) {
    switch -Regex ($text) {
        'Could not resolve host|failed to lookup address|name resolution' { return 'DNS resolution failed' }
        'certificate verify failed|certificate problem|invalid peer certificate' { return 'TLS certificate rejected' }
        'timed out|timeout' { return 'operation timed out' }
        'No space left|disk full' { return 'insufficient disk space' }
        'failed to download.+offline|--offline was specified' { return 'locked crate unavailable offline' }
        'no matching package' { return 'no matching package' }
        'Changed native or Rust inputs' { return 'changed native or Rust inputs' }
        'Expected exactly one bootstrap attempt' { return 'missing or multiple bootstrap attempts' }
        'Unexpected working tree' { return 'Git top level differs from script root' }
        'Unexpected native package inventory' { return 'expected 7 native lists and 12 package records' }
        'Need one VS x64 toolset' { return 'missing or ambiguous MSVC toolset' }
        'Invalid Windows profile' { return 'missing or wrong hosted Windows profile' }
        'Expected x64 Windows tool' { return 'wrong architecture for Windows tool' }
        'Incompatible SDK resource compiler' { return 'incompatible SDK resource compiler' }
        'Refusing redirected input' { return 'redirected input or tool' }
        'Unqualified compiler' { return 'compiler linker or SDK version mismatch' }
        'Unexpected (package|native inputs)|Missing or ambiguous|ABI or version mismatch' { return 'native package graph or version mismatch' }
        '^git (rev-parse|status)$' { return 'Git source recheck failed' }
        'checksum failed|hash mismatch|unexpected hash' { return 'download integrity mismatch' }
        'no release found|not installable|component.+unavailable' { return 'requested toolchain or component unavailable' }
        'parsererror|parseexception' { return 'PowerShell parse error' }
        'parameterbinding|bootstrap\.ps1:.*DiagnosticTag|cannot process argument transformation|cannot bind argument|cannot bind parameter|parameter cannot be found' { return 'PowerShell parameter binding failed' }
        'not recognized|cannot find path|does not exist|no such file' { return 'required command or file missing' }
        'access.+denied|permission denied' { return 'access denied' }
        'idle check' { return 'GetLastInputInfo returned failure' }
        'Missing session input observation' { return 'GetLastInputInfo did not supply a DWORD' }
        'Unqualified runner' { return 'expected GitHub hosted x64 with image identity pwsh 7.6.11 and absolute temp' }
        'Unexpected dispatch operator' { return 'operator does not match both Git headers' }
        'Unapproved dispatch|setup evidence mismatch|Source or build inputs changed' { return 'source or dispatch evidence changed' }
        'Remove build override|Unexpected acquisition override' { return 'disallowed build environment override' }
        'Unexpected Git source redirect' { return 'Git source redirect configured' }
        'already populated|already exists' { return 'task directory not fresh' }
        'search root|search order|search path|Wrong vcpkg' { return 'compiler or SDK search path mismatch' }
        'Unexpected vcpkg source or tool' { return 'pinned vcpkg source or executable mismatch' }
        'receipt seal|Incomplete or mismatched|Missing commands|command evidence' { return 'missing or invalid sealed receipt' }
        'Rust pin|toolchain|release or host mismatch|rustfmt component' { return 'expected Rust 1.100.1 x86_64-pc-windows-msvc with Clippy and rustfmt' }
    }
}

function Get-SetupProblem($problem) {
    $kind = $problem.Exception.GetType().Name
    if ($kind -cnotin 'CommandNotFoundException','ParameterBindingException','ParameterBindingValidationException',
        'ParseException','RuntimeException','MethodInvocationException','IOException','InvalidOperationException',
        'UnauthorizedAccessException','ItemNotFoundException','HttpResponseException','FileNotFoundException',
        'DirectoryNotFoundException','PSInvalidOperationException','ActionPreferenceStopException') { $kind = 'ScriptError' }
    $info = $problem.InvocationInfo
    $where = ''
    if ($info -and $info.ScriptName -match '[\\/](tools[\\/]ci[\\/](bootstrap|hosted|prepare|diagnostics)|scripts[\\/]lib[\\/](common|toolchain|core))\.ps1$') {
        $where = ' at ' + $Matches[1].Replace('\','/') + '.ps1 line=' + [int]$info.ScriptLineNumber
    }
    $reason = Get-SetupHint $problem.Exception.Message
    if ($problem.FullyQualifiedErrorId -match '^DirectoryExist') { $reason = 'task directory already exists' }
    if ($problem.Exception.Message -cmatch '^Remove build override (CC|CXX|CL|LINK|LIB|INCLUDE|LIBPATH|RUSTFLAGS|RUSTC|CARGO_TARGET_DIR|VCPKG_DEFAULT_TRIPLET|VCPKG_BINARY_SOURCES) in this shell$') {
        $reason = "disallowed build override $($Matches[1])"
    }
    if ($problem.Exception.Message -match '(?:^|[\\/])(rustup|cargo|rustc|rustfmt|git|vswhere|clippy-driver)\.exe discovery exit (-?[0-9]{1,10}) ') {
        $reason = "discovery $($Matches[1]) exit=$($Matches[2]) $reason"
    }
    $cause = $problem.Exception.GetBaseException()
    if ($cause -is [ComponentModel.Win32Exception]) { $reason = "Win32=$($cause.NativeErrorCode)" }
    if ($cause -is [Net.Http.HttpRequestException] -and $cause.StatusCode) { $reason = "HTTP=$([int]$cause.StatusCode)" }
    if ($problem.Exception -is [Microsoft.PowerShell.Commands.HttpResponseException]) {
        $reason = "HTTP=$([int]$problem.Exception.Response.StatusCode)"
    }
    if ($cause -is [IO.FileNotFoundException] -and $cause.FileName) {
        $leaf = [IO.Path]::GetFileName($cause.FileName)
        if ($leaf -in 'rc.exe','cl.exe','link.exe','c1.dll','c1xx.dll','c2.dll','lib.exe','vector','libcmt.lib',
            'libcpmt.lib','libvcruntime.lib','stdio.h','Windows.h','d3d11.h','dxgi.h','d3d11.lib','dxgi.lib',
            'kernel32.lib','libucrt.lib','rustc.exe','cargo.exe','rustfmt.exe','clippy-driver.exe','vcpkg.exe') {
            $reason = "missing required file $leaf"
        }
    }
    if (!$reason) { $reason = "HRESULT=$($cause.HResult)" }
    "$kind$where $reason"
}

function Get-NativeHint([string]$directory) {
    foreach ($stream in 'stderr','stdout') {
        try {
            $reader = [IO.File]::OpenText("$directory/$stream.log")
            try {
                $buffer = [char[]]::new(8192)
                $count = $reader.ReadBlock($buffer,0,$buffer.Length)
                $hint = Get-SetupHint ([string]::new($buffer,0,$count))
                if ($hint) { return "$stream matched $hint" }
            } finally { $reader.Dispose() }
        } catch { continue }
    }
    'no recognized tool diagnostic'
}

# The child sends only these records. The parent keeps all other output private.
function Write-SetupRecord([string]$record) {
    if ($setupTrace.tag) { [Console]::Out.WriteLine($setupTrace.tag + $record) }
}

function Start-SetupStage([string]$next,[string]$detail='') {
    if ($setupTrace.stage) { Write-SetupRecord "ok $($setupTrace.stage) $detail" }
    $setupTrace.stage = $next
    if ($next) { Write-SetupRecord "start $next" }
}

function Stop-SetupStage($problem,[string]$detail='') {
    if ($setupTrace.failed) { return }
    $setupTrace.failed = $true
    try {
        $reason = Get-SetupProblem $problem
        Write-SetupRecord "fail $($setupTrace.stage) $reason $detail"
    } catch { Write-SetupRecord "fail $($setupTrace.stage) error detail unavailable" }
}

# Reinspect only on a failed discovery. Never include installation paths.
function Get-CompilerHint($policy) {
    $candidates = @(Get-ToolsetCandidates @(Find-VisualStudio) $policy)
    $details = "matching-directories=$($candidates.Count)"
    $sdkRoot = [Environment]::GetFolderPath('ProgramFilesX86') + '\Windows Kits\10'
    $rc = Test-Path -LiteralPath "$sdkRoot/bin/$($policy.sdk)/x64/rc.exe" -PathType Leaf
    $details += " SDK-rc-present=$rc"
    if ($candidates.Count -eq 1) {
        foreach ($tool in 'cl','link') {
            $item = "$($candidates[0])/bin/Hostx64/x64/$tool.exe"
            $version = 'missing'
            if (Test-Path -LiteralPath $item) {
                try { $version = Get-X64Version $item } catch { $version = 'unknown' }
                if ($version -cnotmatch '^\d{1,5}(\.\d{1,5}){2,3}$') { $version = 'unknown' }
            }
            $details += " observed-$tool=$version"
        }
    }
    $details
}

function Get-SetupLogState($path) {
    if (![IO.File]::Exists($path)) { return 'missing' }
    if (![IO.FileInfo]::new($path).Length) { return 'empty' }
    'written'
}
