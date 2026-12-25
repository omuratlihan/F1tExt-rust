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

Read [Desktop coordination](#desktop-coordination) before the next command.
Substitute your actual IDs.

```powershell
$core = 'core-<32 lowercase hex digits>'
pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Desktop -CoreId $core -DesktopReserved
$desktop = 'desktop-<32 lowercase hex digits>'
Get-ChildItem ".local-artifacts/$desktop/evidence" -Recurse -Filter *.png
```

Review the generated images before packaging. Examine the Stats reference, results,
unsupported and stale states, dialogs, checkmarks, enabled levels, capture uncertainty,
and restored controls. Check countdown activity and expiry using each draft
fixture's two sample records. Compare the same visible controls across renderers.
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
The other supported scales are 100, 150 and 200. Never run the bare executable
as a smoke test.

## Desktop coordination

Only run interactive tests inside a dedicated Windows guest, a usable Sandbox,
or a separately confirmed exclusive host session. A second virtual desktop or
monitor still shares input. Do not run if another agent might be controlling
the desktop. The fixture uses targeted messages, yet showing a window can take
focus. Run the entire driver inside the chosen environment.

The independent coordinator must first verify the machine, session, current
foreground process and absence of other automation. It writes a private UTF-8
`reservation.json` under `%LOCALAPPDATA%\AI-Desktop-Test-Coordinator`.
Never manufacture a reservation from the verifier or infer one from idleness.
Fields are `schema` = `desktop-reservation/1`, `project` = `F1tExt`, `machine`
(local machine name), numeric `session` and `foregroundPid`, `exclusive` = true,
`environment` = `GUEST NATIVE`, `SANDBOX` or `HOST NATIVE`, and integer
`start` and `expires` in Unix seconds UTC (maximum two hours). On a shared host
`cooperating` must also be true after independent agreement with Grind Nations
and any other automation. Unknown activity blocks the run.

Both projects should acquire `Global\AI-Desktop-Test-Coordinator` without
waiting and atomically create `lease.json` in the same directory. Hold both
until cleanup. The file records project, PID, machine, session and expiry.
Normal cleanup checks the file and removes it before unlocking. If interrupted,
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
can supply installed libraries. Trust in local tools, upstream crates, global Cargo
configuration and the Windows machine is assumed. No clean-machine, air-gap or
byte-for-byte rebuild claim follows from a pass.

Desktop requires an unlocked interactive desktop with native 120 DPI, a primary
work area fitting the reviewed coordinates, Windows fonts and both DX11 and OpenGL.
Allow about ten minutes. Park the pointer away from the fixture at the far right.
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

The 16 groups cover the Phase 1 fixtures, rejected command combinations, real
minimize/restore, simulated scale and zero size, worker and timer behavior,
cache corruption and two 30-second continuous samples per invalid state and
renderer. The stronger preference and DPI sequences also check ordered input
receipts, active down, release location, visible checkmarks and file preservation.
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
logs can identify a developer. Even the executable can contain local paths and
debug references. Keep the receipts and candidate private.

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

The package contains only the verified executable, existing project and ImGui
licenses, instructions, sanitized provenance and a five-file inventory. A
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

The [integration note](phase2ea-integration.md) identifies the one commit
that passed hosted Core under the [manual contract](ci/local-draft-contract.md).
Keep Desktop local. A further run and a merge require separate owner decisions.
No paid capacity, alternative CI or public release is authorized.
