# Local Windows verification

Use a fresh 64-bit PowerShell 7.6+ shell on Windows with the prerequisites below.
Start in the checkout or give `-File` an absolute script path. The scripts resolve
the repository relative to themselves. They do not install tools, alter policy or
change global settings. All IDs are printed together with absolute receipt paths.

```powershell
pwsh -NoProfile -File scripts/test-verification.ps1
pwsh -NoProfile -File scripts/verify-local.ps1
```

The first command checks the runner using disposable commands and data. It deliberately
produces a failed child receipt. Use its final **tooling** status and wrapper exit.
The second defaults to Core. An exit other than zero is nonpassing. Never select a
receipt by newest timestamp. Copy the entire printed ID of the successful attempt.

With a clean committed Core, use the following commands for the hidden
render matrix and private archive rehearsal. Substitute the actual Core ID.
Run them serially. Both leave Desktop unqualified.

```powershell
$core = 'core-<32 lowercase hex digits>'
pwsh -NoProfile -File scripts/verify-offscreen.ps1 -CoreId $core
pwsh -NoProfile -File scripts/test-distribution.ps1 -CoreId $core
```

Keep the original checkout, target, Cargo home and native inputs available
in the same shell environment. Later imports recheck compiler path mappings.
For a separate private review of source inputs, see
[source staging](#source-staging).

Read [Desktop coordination](#desktop-coordination) before any interactive
command. Only after independent reservation and the documented preflight
should you continue with the same Core ID.

```powershell
pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Desktop -CoreId $core -DesktopReserved
$desktop = 'desktop-<32 lowercase hex digits>'
Get-ChildItem ".local-artifacts/$desktop/evidence" -Recurse -Filter *.png
```

Review the generated images before packaging. Examine the Stats reference, results,
unsupported and stale states, dialogs, checkmarks, enabled levels, capture uncertainty,
and restored controls. Check countdown activity and expiry against the active
sample and both quiet samples. Compare the same controls across renderers.
Stop and retain evidence for an unreadable or incorrect result. Only after review
confirm the images and probe the extracted executable with the supported fixture.

```powershell
pwsh -NoProfile -File scripts/package-local.ps1 -DesktopId $desktop -ReviewedImages
$package = 'package-<32 lowercase hex digits>'
pwsh -NoProfile -File scripts/verify-artifact.ps1 -PackageId $package
```

`-Suite All -DesktopReserved` on verify-local runs a **new** Core then a Desktop.
Without a reservation Desktop is BLOCKED. A Core PASS is still usable. To retry
Desktop explicitly use the same successful Core ID with a new `-Reason '...'`
describing the correction. Never run more than one interactive job at once.
The artifact verifier uses a graphics device and a hidden offscreen target.
Do not open the candidate directly. Ordinary startup could contact the client.

## Offscreen rendering

The synthetic capture switches use a hidden, disabled, nonactivating Win32
render surface. They do not enter winit's input loop or present a frame.
The verifier checks the requested backend, nonuniform pixels, the Stats hash
and an explicit OFFSCREEN/SYNTHETIC marker. These images cannot qualify
focus, native monitor scaling, input, screen recording or a live account.
Use isolated output and temporary directories. For a single manual frame
pass `--capture-layout output.ppm --no-font-cache`. Add `--opengl` for WGL,
`--minimum` for the minimum logical height or `--dpi=125` to simulate scale.
The other supported scales are 100, 150, 175 and 200. Never run the bare executable
as a smoke test.

`verify-offscreen.ps1` verifies a sealed release build. It serializes 81
cases on each renderer, compares raw RGB bytes by case and checks the
reviewed Stats hash, dimensions and cache repairs. Review the PNGs under
`evidence/dx` and `evidence/gl` separately. There are 22 standard views,
11 synthetic automation cases, 40 minimum-size combinations (765 × 500
logical at 100, 125, 150, 175 and 200%), six startup samples and two corruption
tests per renderer. The Honor and lobby loss cases exercise presentation
only. Rust tests cover transport counts and state transitions.

The three cold/warm pairs per renderer use three fresh cache directories.
Cold means a new application atlas. OS file and GPU caches remain uncontrolled.
`readyUs` starts inside the preview renderer and ends after five draws.
`startupCpuUs` counts process user and kernel CPU time from process start.
`submitUs` and `redrawCpuUs` cover the next 120 unpaced frame submissions.
Readback and presentation are excluded. Working sets and peak are in bytes.
Report each backend separately. These measurements cannot establish displayed
frame rate, real launch latency, visible idle cost or minimize/restore behavior.

## Desktop coordination

Only run interactive tests inside a dedicated Windows guest, a usable Sandbox,
or a separately confirmed exclusive host session. A second virtual desktop or
monitor still shares input. Do not run if another agent might be controlling
the desktop. The fixture uses targeted messages, yet showing a window can take
focus. Run the entire driver inside the chosen environment.

### Attended host reservation

The human session owner must independently confirm exclusive use and
pause other interactive agents for the whole campaign. This includes
Stockfish Overlay and remote controllers. Never run this owner command
from an agent, a verifier, a redirected shell or a scheduled task. No
script can determine whether every other participant has agreed.

Arrange the test time with the verifier first. From this checkout in
a separate, foreground Windows Terminal or console, park the pointer at the
far right and run the following command. Confirm the displayed challenge
only if the desktop is available.

```powershell
pwsh -NoProfile -File scripts/desktop-owner.ps1
```

If Windows has kept the terminal in front of visible test windows, the
operator can use `-VerifierPid` with the positive PID supplied by the
independent verifier. The verifier uses a dedicated PowerShell 7.6 process
and runs the Desktop script in that same process after the reservation
appears. Here `$id` is the full Core receipt ID.

```powershell
& .\scripts\verify-local.ps1 -Suite Desktop -CoreId $id -DesktopReserved
```

The PID is the one from that process's `$PID`, never a PID copied from
the lease. The helper pins the process before the challenge, then checks
the lease identity, session, lifetime, terminal and unchanged input before
asking Windows to [permit that one process](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-allowsetforegroundwindow).
If Windows refuses, the helper withdraws the reservation. Exit the
dedicated verifier process at the end of the attempt. The reservation
format, ownership checks and 30-minute limit are unchanged.

Leave the terminal open and foreground with no input. After 11 seconds
the helper records the foreground process, exact HWND and last input
timestamp. It never takes the verifier lease, launches F1tExt or sends
input. Its private reservation ends after the lease disappears, on input
or terminal closure, or after 30 minutes. The verifier runs separately.
Coordinate before switching windows. A focus change before launch or an
unexpected change during the run invalidates the attempt. If a run is
interrupted, check the verifier and any lease marker before resuming.

### Protocol for independent coordinators

The independent coordinator must first verify the machine, session, current
foreground process and absence of other automation. It writes a private UTF-8
`reservation.json` under `%LOCALAPPDATA%\AI-Desktop-Test-Coordinator`.
Never manufacture a reservation from the verifier or infer one from idleness.
Fields are `schema` = `desktop-reservation/1`, `project` = `F1tExt`, `machine`
(local machine name), numeric `session` and `foregroundPid`, `exclusive` = true,
`environment` = `GUEST NATIVE`, `SANDBOX` or `HOST NATIVE`, and integer
`start` and `expires` in Unix seconds UTC (maximum two hours). On a shared host
also record the exact nonzero integer `foregroundHwnd` and nonzero DWORD
`inputStamp` from `GetLastInputInfo`. The driver rechecks both before use.
The same pair is optional in a guest. Older host records without these
values are rejected. `cooperating` must be true after agreement with everyone
sharing the session, including Grind Nations and Stockfish Overlay when present.
Unknown activity blocks the run.

Run `pwsh -NoProfile -NonInteractive -File scripts/test-desktop-readiness.ps1`
to inspect the prerequisites without taking the lease, launching a fixture
or sending input. Exit 2 indicates a block. Even exit 0 only describes a
snapshot. It grants no permission. Process names cannot identify every
agent or script. Desktop repeats the checks, including before launching a
child and immediately before acting on a verified target.

When a fixture first becomes visible or returns from a deliberate
`SW_MINIMIZE`, the original reserved terminal may still be in front.
The driver allows up to 1.5 seconds for handoff. On the host, after
200 ms with the same terminal, the verifier can make one
[activation request](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow)
for the exact visible fixture. It checks the lease, reservation, input
stamp, both window owners, DPI and client size. It sends no test messages
until it observes the fixture in front and verifies keyboard focus.
Refusal, a different foreground window, changed input or lost ownership
stops the run. It never tries to recover lost focus during interaction.
`SW_MINIMIZE` must return foreground to the coordinator. The separate
`SW_SHOWMINNOACTIVE` timer and CPU cases must keep the same fixture in
front while iconic. Both require an empty client area. The driver binds
the original HWND and thread and checks the root window, class, caption,
PID, visibility and session directly. While minimized, it records the
process's enumerated main window match for diagnosis only. It never
retargets a message to another window. Inspect
`actions.log` and `stdout.log` in the affected case on failure.

Both projects should acquire `Global\AI-Desktop-Test-Coordinator` without
waiting and atomically create `lease.json` in the same directory. Hold both
until cleanup. The file records project, PID, machine, session and expiry.
Successful cleanup removes the owned file before unlocking. If interrupted,
the file remains to block reuse until the coordinator verifies the parent and
all fixtures have exited and archives the old record. Never replace a leftover
file or steal a live lease. Stop on changed authorization,
new input, competing activity or a mismatched target. Retain the invalid
receipt and investigate before obtaining another reservation. Do not replay
clicks. No running verifier can establish cooperation on its own.

## Local profile and missing prerequisites

- Use Git for Windows and rustup with Rust/Cargo 1.100.1 for x86_64-pc-windows-msvc,
  rustfmt 1.11.0-stable and Clippy 0.1.100. A matching installed stable alias
  is accepted only if the numeric project pin is unavailable or that exact alias
  is the checked override. The verifier disables rustup auto-install, resolves the
  actual bin directory and checks host and versions. Unqualified proxy commands
  outside the scripts can try to install a missing numeric pin.
- Use one Visual Studio toolset 14.52.37025 with x64 cl 19.52.37029.0 and
  link 14.52.37029.0. Discovery combines vswhere registration with both
  standard Program Files layouts. Use Windows Kits 10.0.26100.0 and a plain
  shell without competing Rust, compiler, target, test thread or linker overrides.
  The verifier sets child-only include, library, compiler and linker paths and
  requires evidence for the Windows target, static CRT and native commands.
- Set `VCPKG_ROOT` in the shell to an absolute classic vcpkg checkout. The validated
  reference is `1a063e61fef35178469e1f944d9b9cf794e41205`. Use static x64
  FreeType 2.15.0 with brotli, bzip2, png and zlib, installed metadata, ABI
  records and SPDX files. Inspect the recorded checkout, dirtiness, package
  versions, features and hashes. Checkout HEAD is an observation. The producing
  checkout of preinstalled packages remains unknown.
- To bootstrap separately, provision a disposable Windows workspace with its
  own tool homes, the approved VS and SDK components, the exact minimal Rust
  toolchain plus rustfmt and Clippy, and an isolated vcpkg checkout at the
  reviewed revision. Bootstrap there and install
  `freetype[brotli,bzip2,png,zlib]:x64-windows-static`, retaining the build,
  triplet and registry records. Populate a separate Cargo cache with the locked
  sources for this target before verification. Reuse the existing installation
  when ready. Never switch or rebuild a shared checkout to make a check pass.
  Retain independent native build evidence for an empty installation tree,
  verified inputs, compiler commands and both static runtime modes. Core
  records the observed inputs separately from this producer evidence.

## What the gates check

Core always uses a fresh, exclusively created `target/q*` for Cargo target and
build directories. Crate caches, MSVC, the SDK and installed libraries are reused.
Formatting, strict all-target Clippy, normal parallel debug and release tests,
release build, whitespace and empty-index checks run sequentially. Cargo dependency
resolution uses `--locked --offline` and cache misses fail. The wrapper verifies
test summaries against the ordinal SHA-256 of all passing names joined with
`|`. Intentional inventory changes require independent review before updating
the digest. Logging an exit code cannot replace the summary or required evidence.
See [Cargo build](https://doc.rust-lang.org/cargo/commands/cargo-build.html),
[compiler messages](https://doc.rust-lang.org/cargo/reference/external-tools.html)
and [rustup override precedence](https://rust-lang.github.io/rustup/overrides.html).

The native record covers tool identities, selected SDK, header and library
fingerprints, the classic [vcpkg installation tree](https://learn.microsoft.com/en-us/vcpkg/reference/installation-tree-layout),
ABI records, package-owned bytes and available build metadata. The SDK sample
does not capture every compiler input. A [binary cache](https://learn.microsoft.com/en-us/vcpkg/reference/binarycaching)
can supply installed libraries. The Core child environment retains static CRT
linkage, applies [Rust path remapping](https://doc.rust-lang.org/rustc/remap-source-paths.html)
to both spellings of the profile, Cargo home, project and build roots, and
sets the [MSVC PDB reference](https://learn.microsoft.com/en-us/cpp/build/reference/pdbaltpath-use-alternate-pdb-path)
to the filename. A forced include keeps the native assertion handler, line
and expression while substituting a public component name for the source
path. Core verifies those compile inputs. It scans the release binary for
private roots and credential patterns as UTF-8 and both UTF-16LE alignments.
More specific source paths take precedence when the Cargo cache or target
directory is inside the checkout.
The verified profile passes `/Brepro` to the pinned MSVC linker. This
switch is absent from the tool's help output. Core requires the command
and the [reproducible PE debug entry](https://learn.microsoft.com/en-us/windows/desktop/debug/pe-format#debug-type)
in the x64 image. It computes size and SHA-256 from the same bytes that
passed the scans. Treat the marker as evidence of the link mode. Compare
a second build directly to establish equality for a given set of inputs.
Trust in local tools, upstream crates, global Cargo
configuration and the Windows machine is assumed. No clean-machine, air-gap or
byte-for-byte rebuild claim follows from a pass.

Desktop requires an unlocked interactive desktop with native 120 DPI, a primary
work area fitting the reviewed coordinates, Windows fonts and both DX11 and OpenGL.
Allow about ten minutes. Park the pointer away from the fixture at the far right.
Park the pointer before entering the confirmation. A fixture moving under
a stationary pointer can generate extra move events in the DPI trace.
Avoid keyboard, mouse, remote-control, session and window changes. The suite uses
posted Win32 messages to its own windows and isolated APPDATA, LOCALAPPDATA and
temporary directories. It checks PID, title, visibility, observed focus/geometry,
[desktop activity](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getlastinputinfo)
and [target hit testing](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-windowfrompoint).
These sampled checks can miss transient interference. Different foreground and
fixture threads are possible after deliberate transitions. A visible target is
required for each pointer message. Minimized intervals instead require matching
state and zero presentations. Unexpected interference invalidates the attempt.
There is no automatic click or run retry.

The 17 groups expect 69 bounded child runs and 211 images. The original
16 cover the Phase 1 fixtures, rejected command combinations, real
minimize/restore, simulated scale and zero size, worker and timer behavior
and cache corruption. The additional Stats group drives rank and history
on both backends. Check loading, stale rejection, retry, detail selection
and reordering against the finite response plan. The preference, Stats and
DPI sequences compare posted and received input. Check visible focus,
mouse release location, checkmarks and preservation of local files.

Each renderer has four timed restore cycles, two visible idle intervals of
at least three seconds, and two continuous-mode intervals of at least 30
seconds for each invalid surface (minimized and simulated zero). Each of
these idle or invalid intervals records seven samples of cumulative process
CPU, working set and private bytes. Review deltas with the associated
presentation and worker counters. Startup and restore observations bound
time until the driver sees a first-present trace. They include polling and
driver overhead. They cannot establish GPU completion or prove a leak.
Native 120 DPI is 125%. Other simulated values do not exercise a physical
monitor transition. Leave unavailable hardware cases open.

Controls and server outcomes are synthetic. There is no live client, provider
or native capture-setting test. See the [remaining verification matrix](phase1-verification-matrix.md).

## Evidence and recovery

Each attempt owns `.local-artifacts/<kind>-<guid>/`. The initial nonpassing
`receipt.json` becomes a final `f1text.local/1` record with a separate
`receipt.json.sha256`. It contains gate status, run links, arguments, exits,
durations, prerequisites, counts, observations and relative evidence hashes.
Logs, step records, driver observations, images and sample JSON are under
`evidence/`. The qualified executable lives in `candidate/` under Core.
The evidence list excludes itself, receipt files, temporary work and Cargo
output. The source manifest covers Git-listed tracked and new application,
native, Cargo, license, toolchain, workflow and verification inputs, including
all of `tools/ci`. Documentation is
checked separately so updating an already modified report does not change the
tested digest. Changing the path/status list invalidates the checkout match.
Keep the original Cargo executable in the recorded target as well as its
sealed copy. Import rechecks both. Cargo cleanup would leave the records
intact but require a new qualification. Commit, working status and byte
hashes remain distinct. Run paths and local
logs can identify a developer. Pattern matching cannot prove every path
or sensitive value is absent. Keep the receipts and candidate private.

Process arguments use [.NET ArgumentList](https://learn.microsoft.com/en-us/dotnet/api/system.diagnostics.processstartinfo.argumentlist).
The wrapper uses [bounded waits](https://learn.microsoft.com/en-us/dotnet/api/system.diagnostics.process.waitforexit)
and [owned process cleanup](https://learn.microsoft.com/en-us/dotnet/api/system.diagnostics.process.kill).
A command timeout, harness error, exit mismatch, missing file, input drift or
interruption cannot qualify an attempt. Abrupt process or machine loss may
leave a partial record and orphaned work. Inspect only the identified PID,
start time and command before any manual cleanup. Preserve failed attempts,
correct the cause and start a new ID. Never delete a shared target, evidence
or cache to obtain a pass. Archive the linked attempts together before
retiring task-owned scratch space.

## Private archive verification

`test-distribution.ps1` creates a `rehearsal-…` receipt and a private
`PRIVATE-OFFLINE-REHEARSAL.zip`. It reconstructs the payload from Core a
second time, checks identical ZIP hashes on that runtime and extracts into a
new directory. The extracted Windows version fields and `--version` must
match Cargo. The query must leave both isolated app data roots empty.
The verifier also checks the extracted executable against the Stats reference
using both renderers. It reimports Core and rechecks the ZIP and checksum
before reporting success. Rehearsal receipts cannot be passed to the package
or artifact verifier. Neither the test nor the archive authorizes distribution.

Both paths include the verified executable, project and ImGui licenses,
instructions, sanitized provenance, `components.json`, a combined notice
file and `RUST-LIBRARY-COPYRIGHT.html`, plus the inventory of these eight
files. The Rust copyright report and license texts must match the release
and compiler revision. The component list uses Cargo
compiler records, including build-time tools. It reads the locally cached
crates.io archives only after matching their locked checksums. Keep the
original registry cache and vcpkg copyright files. Source headers cover the
two generator packages without separate root notices. An additional
[ImGui notice](../native/imgui/NOTICE.txt) records the fallback font,
cimgui, stb and character table sources. The verifier binds it to the
compiled `imgui-sys` archive and the exact Core input. The `embedded`
entry in `components.json` hashes the supplement with LF line endings.
Source staging checks the same notice before copying project inputs.
Review the notice and pins again when updating the binding or font sources.
The five native library packages use SPDX-verified vcpkg files.
Review redistribution rights and
corresponding source separately. Packaging scans each entry, including
decoded JSON keys and values, for private paths and credential patterns. A
separate SHA-256 covers the whole ZIP. Independent verification checks the
flat exact allowlist, [entry attributes](https://learn.microsoft.com/en-us/dotnet/api/system.io.compression.ziparchiveentry.externalattributes),
case collisions, lengths and bytes before writing. It compares the new
extraction again and runs only a bounded synthetic Stats capture. Preserve the
matching checkout and Core, Desktop and package records. Local hashes detect
changes within this chain. They provide no publisher authentication.
The import checks the recorded gate observations, process and image evidence
and raw file hashes. It relies on the original runner for the individual UI
assertions. Run the smoke check alone. It has its own isolated working directory
and timeout and does not acquire the interactive driver's mutex.

### Source staging

`pwsh -NoProfile -File scripts/stage-source.ps1 -CoreId $core` creates a
separate private `PRIVATE-SOURCE-REVIEW.zip`. It requires a clean Core and
the original locked crate cache, a clean matching vcpkg checkout with
its cached source archives, and `.local-artifacts/rust-src-1.100.1.tar.xz`.
Use the `rust-src` component's `xz_url` and `xz_hash` from the installed
toolchain's `lib/rustlib/multirust-channel-manifest.toml`.
Check the component checksum in the manifest against the pin in
[the staging helper](../scripts/lib/source.ps1). The helper makes no
downloads. Preserve upstream archives intact.

The script hashes the project inputs against Core and reads selected documents
and notices from their Git revisions. It runs locked, offline `cargo metadata`
for the verified Windows target with the Core toolchain and a separate target
directory. Every compiled package must appear in the graph. Resolution can
also require archives without a compiler artifact. For example, `cc` pulled in
`jobserver` and `getrandom` on the reviewed lock. The script checks all these
archives against `Cargo.lock` and lists the resolution-only packages separately.
Native sources, ports, triplets and build scripts are
checked against SPDX and ABI records. It scans decoded manifest metadata
and reads every ZIP entry back in order to compare its bytes. Third-party
source contents still require review. Staging excludes the build toolchain,
registry index and full vcpkg checkout. Follow the
[distribution checklist](release-review.md#distribution-review) before
offering any source or binary package.

To check the source independently, compare the archive to its original
receipt and regenerate the allowlist before writing any files. Use fresh
directories for the project, Cargo home, target and temporary files.
Populate the approved crates.io index separately and use only the verified
staged crate archives. With the original toolchain, native installation,
source mappings and link flags, repeat the locked offline release build.
Check all compiler inputs, native command records, the private path scan
and the final byte digest against Core. Do not substitute the rebuilt
executable for the sealed, tested copy.

The [integration note](phase2ea-integration.md) records a historical hosted
pass. The [manual contract](ci/local-draft-contract.md) requires a fresh
first attempt for each reviewed SHA. Check the actual public runner class
and permission before dispatch. Keep Desktop local and review the
[release gates](autonomous-program.md) independently.
