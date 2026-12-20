# Phase 4A · An opt-in egui Stats screen

The Windows prototype demonstrates history and selected match detail. The
default build and the existing package still launch Dear ImGui. No replacement
of the working application or parity across the other screens is implied.

## Run the offline guide

Use an x64 Visual Studio developer shell with the Windows SDK at the
repository root. If the numeric rustup pin is missing, use `cargo +stable`
only after confirming that `rustc +stable -Vv` and `cargo +stable -Vv` both
report 1.100.1 and x86_64-pc-windows-msvc. The first command is only
needed to populate a missing cache after reviewing the lock.

```powershell
cargo fetch --manifest-path prototype/Cargo.toml --locked --target x86_64-pc-windows-msvc
cargo build --manifest-path prototype/Cargo.toml --release --locked --offline
cargo run --manifest-path prototype/Cargo.toml --release --locked --offline -- --demo
```

Without a target override the new executable is
`prototype/target/release/f1t-egui-prototype.exe`. No arguments also starts
the guide. Follow the enabled button or game and click **Show reply**.
The guide uses the same finite twelve reads as the [ImGui
fixture](phase3b-stats-history-presentation.md#offline-history-scenario).
It switches players twice, then shows an empty list, a timeout, recovery,
a participant failure, retry, cached selection and reordered history.
Restart to replay. The script only accepts its next action. A one-shot
15-second release allows a paused guide to continue. If the event loop
cannot run, the existing 30-second worker watchdog can end the script.

`--demo-trace` adds offline frame, hit point and renderer diagnostics.
`--live-read-only` as the sole argument instead starts the existing LCU
worker. It may read the configured install path, lockfile and local client
data. Only history and detail can be submitted from this binary, including
the service's normal identity, champion, friend and rank reads. It starts
no automation. The opt-in live path is unqualified. No live mode is needed
for verification. Mixed and malformed arguments exit before startup.

## Design and boundaries

* A separate Cargo package has its own lock and a library target rooted at
  `src/prototype_core.rs`. This compiles the same production modules as the
  original binary without running the root C++ build script. The model
  and job enum still reference other panels. The library exposes those
  existing services, including writes. The adapter confines this screen
  to two reads. No dummy service types or copied parsers are needed.
* The ImGui-only bot fixture now belongs to the original binary. Four
  existing route constants are crate-visible. The serialized ready config
  moved verbatim to a submodule so preferences can compile without the
  automation controller's ImGui view. Window operations still reference
  winit. No Stats, worker, LCU, ImGui layout or native function changed.
* A click calls `Requests::submit` with `Job::History` or `Job::Detail(id)`.
  The serial worker owns the client, `Service` and caches. It queues events
  before requesting repaint. The eframe logic pass drains without waiting.
  `Event::project` checks receipt, generation and player before replacing
  the model, progress or error. Widgets borrow `State::snapshot` and use
  `Status`, stable game IDs and the service's rank labels.
* A failed detail keeps history available. Repeating the row retries it.
  A completed refresh clears selection even when the same game moved.
  The fixture delivers two obsolete successes. The adapter also replays
  the actual failed receipt while its same-game retry is pending.
* Dropping the adapter signals closure and releases both the inbox and
  the fixture gate. The main thread joins after the event loop returns.
  Cancellation is logical. A live exit may wait for the in-flight service
  read, including remaining rank requests. An unobserved identity change
  within an unchanged session cannot be detected by this screen.

## Build and dependency review

The base is [Phase 3B](phase3b-stats-history-presentation.md) at
`b5c443b8df90cf21e5c4089946949d8fc6cf399c`, tree
`70344b1089e9522914f1f110810c4046676e7766`. The fetched main was still
`e56c0d23829633e23895e1f68271a95ce1d37f29`. The new branch is
`feat/f1text-egui-prototype`. An ignored archive and copies of the previous
receipts preserve the baseline.

* [eframe and egui 0.38.1](https://github.com/emilk/egui/releases/tag/0.38.1)
  use the same version of egui-winit and egui-wgpu. The exact eframe pin
  and lock select wgpu 30.0.2 and winit 0.30.13. Only `default_fonts`
  and `wgpu` are requested on eframe. No persistence, custom fonts, glow
  renderer, link handling or clipboard integration was enabled.
* The application requires Rust 1.100.1 here. The highest declared Windows
  dependency requirement is 1.95, including egui. 41 dependencies declare
  no minimum. No earlier toolchain was qualified. The verified installed
  stable alias matched Rust/Cargo 1.100.1 on x86_64-pc-windows-msvc.
* A disposable manifest was resolved from a copy of the original lock.
  All 349 registry records in the prototype lock have crates.io checksums.
  The sparse index matched all 102 new name/version pairs and reported
  none yanked at inspection. The filtered Windows metadata contained 215
  dependencies, including 88 of those new pairs. All 215 cached archives
  matched their checksums. The release compiler emitted artifacts for
  210 distinct dependency packages. These counts exclude the project.
  The 14 remaining new archives are outside the Windows metadata.
  Their checksums matched and their manifests all offer MIT terms.
* The original 296-entry lock, manifest and build script are unchanged.
  The new 350-entry lock includes its root. The selected kurbo requires
  newer arrayvec and smallvec, and wgpu's GLES path uses glow 0.17.0.
  Windows release evidence includes glow and glutin_wgl_sys, even with
  eframe's glow renderer disabled. The native wgpu backends include Vulkan,
  DX12 and GLES. This screen used Vulkan. The release graph contains no
  ImGui, FreeType, cc or vcpkg. The build ran without VCPKG_ROOT. MSVC,
  the SDK, system TLS, Win32 calls and graphics drivers remain. PE imports
  include dxgi.dll and opengl32.dll. The original EXE still builds its own
  C++ bridge, ImGui and static FreeType.
* The prototype remains GPL-3.0-only. The egui family and wgpu offer MIT
  or Apache-2.0. Before distribution, collect copyright, licenses and
  applicable [Apache notices](https://www.apache.org/licenses/LICENSE-2.0),
  Unicode and other third-party terms and provide corresponding source.
  Use the Apache option for self_cell. Include the [Ubuntu font
  licence](https://canonical.com/legal/font-licence), Hack/Bitstream Vera
  and icon notices for the embedded fonts. The default font crate also
  declares OFL-1.1. Its optional monochrome emoji fonts were disabled.
  No prototype packaging, license bundle or release was qualified.

The verification inventory now covers the prototype sources and lock
while excluding the nested target directory. The new-file check accepts
only the additional literal `prototype/Cargo.lock` under the same text
checks. This extends provenance coverage. The root Core gate continues
to compile only the original application. The prototype's library target
uses the original package's tests for the shared modules. Its binary tests
exercise the actual adapter and egui passes.

## Windows qualification · December 20, 2026

The 77 working inputs shared by both qualifications have SHA-256
`1308A94C6B2770935E2E26A933C4E312CB9415DA0ED94396BC85D0260F16E0DA`.
The prototype lock's working bytes hash to
`F5C884F017C40E228217F6266007F0E498D7B2FF28C724506024C222C9922E3F`.
Documentation is outside the build digest. The verifier selected MSVC
19.52.37029.0, linker 14.52.37029.0 and SDK 10.0.26100.0.

| Local commands | Exits | Result |
| --- | --- | --- |
| `pwsh -NoProfile -File scripts/test-verification.ps1` | 0 | 36/36 including expected child failure |
| `pwsh -NoProfile -File tools/ci/test-hosted.ps1` | 0 | 95/95 local simulations |
| `pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Core` | 0 | Fresh legacy target, original test-name digest |
| `cargo fmt --all --check` and `cargo clippy --all-targets --locked --offline -- -D warnings` | 0 each | Both packages |
| `cargo test --locked --offline` and `cargo test --release --locked --offline` | 0 each | Original 172/172 in both, prototype 4/4 in both |
| `cargo build --release --locked --offline -v --message-format=json-render-diagnostics` | 0 each | Both executables verified separately |
| `git diff --check` and `git diff --cached --quiet` | 0 each | Before staging |

For each prototype Cargo command above, insert
`--manifest-path prototype/Cargo.toml` after the subcommand. The target
was set explicitly to x86_64-pc-windows-msvc. Review also used locked,
offline `cargo metadata --format-version 1 --filter-platform x86_64-pc-windows-msvc`,
`cargo tree --target x86_64-pc-windows-msvc -e normal,build,features`
and `dumpbin /dependents`.

The first prototype debug run exited 101, with three passes and a failure
in the headless draw test. epaint diagnosed an unconsumed texture delta.
That harness now explicitly clears texture updates without a GPU, checks
draw shapes and exercises idle and pending frames. Both profiles passed
afterward. Other assertions cover strict argument isolation, closed
channels, gate release at shutdown and missing identities. No original
test was replaced or disabled.

| Executable | Bytes | SHA-256 |
| --- | ---: | --- |
| f1t-rust.exe | 6,600,192 | `88864DF55A985FCF3943F7E92E0A045D797E1169E14E74B8F1F00F62FA07D31A` |
| f1t-egui-prototype.exe | 16,545,280 | `FDD5EF0524FF3AB40B377F063B67B7D6BF650904210B2C742CD718C2B8793203` |

Both GUI campaigns used a reserved 125% DPI desktop, isolated preferences and
temporary folders, the exclusive desktop mutex, input monitoring, PID
and visibility checks. The Stats worker received mock HTTP responses.
No League account or external data provider was used.

The first egui driver attempt `egui-eaed8b3c3fc74462bcd66b5539445b9c`
exited 1 after the initial posted click failed to start a read. A cursor
leave can clear egui-winit's pointer between messages. The driver queued
each move, press and release together at the verified widget center.
The same binary then passed `egui-a00efc5298a84a67897ad6c4cabf0013`
with exit 0. Both processes exited 0. The traced guide had 24 clicks
and exactly twelve reads. The second process closed with a read held.
The input was native Win32 message delivery with synthetic client data.

All 28 egui PNGs were inspected. The guide grew from 950×613 to 1020×625.
Frames 04–06 show the empty list, timeout and populated retry.
Frames 07–09 show the two preserved rows on participant failure, a third
rejected reply during retry and Gold IV then Silver III. Frames 10–13
show cached game 42, cleared detail after refresh, the same game at row
two and restored content. The visible 3.507-second and minimized
30.116-second idle samples recorded 0.015625 and 0.171875 process CPU
seconds respectively, with zero logic and UI passes in both intervals.
This is a bounded spin check. No speedup or GPU utilization is claimed.

The original executable changed, so the full campaign ran on the new Core.

```powershell
pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Desktop -CoreId core-ffeeb4247e87433eb5709ef61e7978e1 -DesktopReserved
```

Desktop `desktop-edde902725244a8b8088073ba04cc10c` exited 0 with 16/16
groups and 65 expected process exits including 13 intentional rejections.
All 143 PNGs were inspected on contact sheets, with full-size checks of
Stats, the bot fixture and patch recovery. The six original Stats PPMs
matched SHA-256
`7F81FBEA6FC4405ADB0324FD7EE14BEE078A99F8D67F1F75E043578603A670E1`.
All eight minimized or simulated zero-size samples exceeded 30 seconds
without redraws or presentations. The two executables have different
window titles, entry points, build graphs and receipts.

Supplement `stats-a084c7d7c6b646ccbfd76a8baa16130b` passed 4/4 using
`--stats-test`, `--stats-test-opengl` and their history equivalents.
The driver and all processes exited 0. All 68 screenshots were reviewed
and all 34 DX11/OpenGL pairs were byte-identical. The same offline
history script in both frontends ended with game 42 second, Ashe in
Solo/Duo and the opponent ranked Gold IV. Screenshots, failure logs,
source manifests and binaries remain in ignored local storage.

Two independent read-only reviewers examined the shared boundaries and
Windows qualification. The debug texture cleanup issue was resolved
during review. The design retains the existing worker's shutdown and
live-session limitations. The publication handoff records the reviewers'
final dispositions and the exact GitHub readback for this document.

## Migration inventory

Seven tab names remain in `src/ui.rs`, including the conditional Launch
tab. These are inclusive source lines from the unchanged ImGui file.
The 355-line match section at 3007–3361 is the reference for effort.
The estimates include fixtures and ownership checks. They are relative
engineering judgments, not schedule commitments. Shared helpers overlap.

| Remaining controls | ImGui lines | Relative effort and main dependencies |
| --- | --- | --- |
| Stats rank, restrictions, mastery | 2945–3006 | Smaller. Reuse the three Stats reads and the rank fixture. |
| Stats summaries, sorting, extra columns, copy, players, filter and shared games | 3007–3498 | Similar. Summary and participant data, clipboard, People and Shared caches. |
| Info lookup, rank, copy and social actions | 2831–2916 | Read-only part smaller. Inspect by name or ID, then separate account-bound confirmations for actions. |
| Launch, locale and arguments | 2686–2757 | Similar. Preferences, install discovery, Windows process launch. |
| Settings, process choice, backup, capture and maintenance | 2519–2685 | Larger. Save/exit recovery, HWND ownership, Windows operations, confirmation dialogs. |
| Profile status, rank, badges, icons and skins | 2017–2204 | Larger. Controls and account-owned reads and writes. |
| Build sets and runes under Game | 1788–2005 | Similar. Lists, selected IDs, deletion confirmation and refresh. |
| Misc client controls, performance restore, friends, minimap, loot and account actions | 2205–2518 | Larger. Process binding, file recovery and action-specific outcomes. |
| Game queues, private rooms, bots, roles and invites | 210–592, 1339–1461 | Larger. Lobby updates, advertised options and stale selections. |
| Draft, chat, acceptance, picks, bans and swaps | 393–723, 1007–1262 | Larger. Config revisions, ready worker and automation receipts. |
| Counter | 724–904, 1573–1777 | Similar to larger. Patch, locked identities, availability and provider cache. |
| Honor, return to lobby and report review | 905–1006, 1274–1338 plus Game | Larger. Postgame ownership, unknown outcomes and terminal-empty ambiguity. |

The next small parallel pair is **ranked Stats** and **read-only Info**
(Me and search, without social actions). They have separate result fields
and can use separate fixtures. Agree on one foreground admission path and
context-change handling before integration. Independent development does
not imply concurrent client jobs. Keep window and settings recovery on
their own integration path. Retire the native legacy chain only after
feature parity and fresh Windows verification.

## Limits

This prototype covers one read-only flow. The scripted history totals and
participant figures are independent samples. They cannot establish live
agreement between endpoints. The guide permits a single click sequence
and the native test released replies manually. Free selection in live mode,
non-Latin font coverage, accessibility, clipboard, durable settings,
mixed-monitor DPI, older Windows, graphics fallback, offscreen readback,
capture effectiveness and Honor terminal-empty handling remain open.
Hosted Core and Desktop were not run. Public release is unqualified.
The branch does not inherit hosted results from another revision.
