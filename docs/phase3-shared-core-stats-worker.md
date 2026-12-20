# Phase 3 · Shared Stats worker coordination

December 20, 2026 · [Roadmap](rust-migration-roadmap.md) · [Verification matrix](phase1-verification-matrix.md)

**Local Phase 3 COMPLETE for the first extraction.** Core and all 16 Desktop
groups passed on one executable. The scope is one serial worker with the existing
Windows services, ImGui UI and two renderers. The build, native dependencies,
preferences schema, gameplay features and packaging are unchanged.

## Ownership and routing

Previously `run_window` created two queues and ran the entire client thread
inside `main.rs`. The GUI can now supply a sink for `stats::worker::Event`,
submit existing jobs and observe session changes without linking its command
or result types to ImGui or winit. The application remains Windows-specific.

| Responsibility | Before | Now |
| --- | --- | --- |
| Admission, visibility, worker launch | Inline in the window function | `worker::channel`, `Requests` and `Inbox::start` in `src/stats/worker.rs` |
| Connection refresh, identity, polling, dispatch, completion routing | Spawn closure in `main.rs` | `Inbox::run`, one client and one mutable `stats::Service` with per-session model and caches |
| Generation checks | Inline in the window event match | `Event::accept` checks the current projection before releasing foreground loading or delivering partial updates |
| UI and lifecycle | `main.rs` and `ui.rs` | The same adapters own widgets, snapshots, retry scheduling, redraws, save decisions, final exit and joins |

`src/stats.rs` exposes the module. `src/main.rs` wraps a domain event in a
boxed winit user event. `src/window_fixture.rs` still sends synthetic local
notices every 100 ms in active mode. These notices test window traffic.
The separate `src/stats/worker/fixture.rs` runs the real inbox and service.
`src/lcu.rs` shares the finite request queue with this fixture. A scripted
client rejects real refresh and checks every requested method, path and body.
The ordinary client keeps its existing loopback, authentication, TLS, proxy,
redirect and error handling. Only the Stats page is drawn in this isolated
mode using the same `src/ui.rs` method as the production tab.

## Preserved contract

| Path | Behavior and regression evidence |
| --- | --- |
| Job queue | One slot, nonblocking submission. UI labels accepted foreground work. Smoke retains its earlier label-first ordering. Busy bot requests show the existing error. A stale queued generation never runs. Pressure, disconnect and sink-loss tests cover admission. |
| Sessions | Refresh before each iteration. Reset on generation or connectivity change and retain a weak binding. Retry missing identity after three seconds. Recheck after identity, patch and jobs. History and rank tests retain unrelated state on failure. |
| Completion | Ordinary jobs use the submitted generation and serial foreground loading. A changed post-job refresh still yields a disconnected reset before the following session. Previously its snapshot generation obscured the original owner. Carry that owner separately. The reset can finish the old request, including its status, only while that generation is still displayed. A later projection rejects both old successes and errors. |
| Metadata and polling | A separate one-slot patch queue and per-attempt reply precede the one-second job wait. Player and generation guards stay in place. `patch::State` checks at 250 ms and retries at 2, 4 and 8 seconds. On timeout, game visibility gates draft and eligible three-second invite polling. Misc prefetch runs once when visible per session. |
| Special results | Draft changes precede Counter availability with generation, session and attempt. Report loads keep generation and game ID, six attempts and 250 ms queue deferral. Provider keys, display patch and UI retry state remain in their existing owners. Cleanup and legacy launch notices follow completion. |
| Writes | The queue also serves social actions, reports, builds and runes, client controls, lobby and draft changes, rooms and bots. Dispatch stays in the original services. A timed-out simulated status write gains neither confirmation nor replay. Existing report tests cover unconfirmed sends. No external exactly-once guarantee. |
| Shutdown | A failed save and Cancel leave the window usable. Only final exit or loop exit sets the shared flag. The worker checks it before dispatch after waking. Already running calls can finish. A closed sink or job channel ends the loop. The event closure releases senders before the Stats and Ready joins. The independent read-only provider thread remains detached. |

## Verification

The tested checkout starts at the three-document Phase 2C checkpoint
`05abdd38a30dc193ed29051158d8a76a4c8d5aa7`, parent
`2fb3d5e3ed0041ac082edbdf0bcccb63f945b2f4`. Both identities matched the
verified noreply headers. The earlier Phase 2A receipts retain their original
dirty checkout. The existing mapping relates their 57 inputs to the corrected
parent by identical trees and reversible line-ending conversion.

The test inventory retains 157 names and assertions with no renames.
Seven tests in `src/stats/worker/tests.rs` cover history and rank recovery,
held success and failure, a disconnect during work with a full queue,
final exit during a read, idle disconnect and sink loss, uncertain mutation
and the independent patch slot. A CLI regression in `src/main.rs` rejects
malformed and combined Stats fixture switches before live dispatch.
Both reviewers independently recomputed the new 165-name digest
`D4D4ABCDDF855436DE9F268E18DF37E83678EA4EE30F88B0206DD71DA8BB1CC9`.
Only this constant changes in `scripts/lib/core.ps1`.

### Headless results

Use the [local verification guide](local-verification.md) with this inventory.
The fresh target was `target/q3dcd7e0ddbbe`. The installed stable alias matched
Rust and Cargo 1.100.1 on x86_64-pc-windows-msvc. MSVC 19.52.37029.0,
linker 14.52.37029.0, SDK 10.0.26100.0 and FreeType 2.15.0 on
`x64-windows-static` matched the local profile. The build retained static CRT
and native compile checks. Original installed package build provenance
remains incomplete.

| Invocation | Exit and observations |
| --- | --- |
| `cargo test --offline --locked -- stats::worker` | 0, first six focused tests |
| `cargo test --offline --locked -- stats::worker stats_fixture_rejects` | 0, eight focused tests after review. `cargo clippy --tests --offline --locked -- -D warnings` also exited 0. |
| `pwsh -NoProfile -File scripts/test-verification.ps1` | 0, 36 controls in this checkout, including expected synthetic rejections |
| `pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Core` | 0, one qualifying pass. The following seven rows are its steps. |
| `cargo fmt --all --check` | 0 |
| `cargo clippy --all-targets --locked --offline -- -D warnings` | 0 |
| `cargo test --locked --offline` | 0, 165 passed |
| `cargo test --release --locked --offline` | 0, 165 passed |
| `cargo build --release --locked --offline -v --message-format=json-render-diagnostics` | 0 |
| `git diff --check` | 0 |
| `git diff --cached --quiet` | 0 |

Both parallel runs matched the exact inventory with zero failed, ignored,
measured or filtered tests. The summary reader also rejected the old inventory
and a same-count substitution. The 21 draft validator cases are historical
Phase 2B evidence. The draft and its tools still match their working hashes.

| Identity | SHA-256 |
| --- | --- |
| 60 working inputs, including all new Rust files | `3C8C2C7DB65D4276AF26F631E72ACEC250936978AD6AC5805606E27447A6DC47` |
| Native profile | `E76046F7CB889CC6B3E4B0BA112EB36BB6E3B5F0938F4346BC1C47CAE04051BB` |
| Core receipt | `9C9235951D6A4E763634BD4C61F24CCAE6B76CF778EEFB7BC5C94BC4EBA4BA73` |
| Cargo output and sealed copy, 6,532,608 bytes | `6833379E2BA874969542B1928637EF6F2FBDF3EA0C209A768FF922A83D155209` |

The recorded checkout was dirty with an empty index. Documents are outside
the build digest. All delivered paths were already in the recorded status.
The working files use CRLF. Git stores LF for these inputs except for the
unchanged CRLF blob `src/palette.rs`. The receipt covers the tested working
bytes. The commit check compares the blobs after reversible conversion.

## Native verification

The preselected scope is all 16 groups in the [local runner](local-verification.md)
because the worker serves multiple screens and shares final exit handling.
The command for the reserved run was
`pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Desktop -CoreId core-3dcd7e0ddbbe43608a52b92a015dd1d4 -DesktopReserved`.
The driver used isolated application and temporary directories, PID and
window checks, 120 DPI and real DX11 and OpenGL presentation. It exited 0
on the first attempt. All 65 process exits matched expectations, including
13 expected exits of 1. The executable and source hashes matched Core before
and after both the canonical and supplemental runs.

| Coverage | Passing groups |
| --- | --- |
| Counter and input | `counter`, `counter-guard`, `regress`, `pointer`, `timers` |
| Delivery, DPI and rendering | `dx-events`, `gl-events`, `second-dpi`, `gl`, `cache` |
| Window and save recovery | `window-guard`, `preference-guard` |
| Minimized and simulated zero-size | `dx-perf`, `gl-perf`, `dx-perf2`, `gl-perf2` |

* The Stats PPM matched the historical reference
  `7F81FBEA6FC4405ADB0324FD7EE14BEE078A99F8D67F1F75E043578603A670E1`.
  Cache cold, warm, damaged and OpenGL paths retained the same reference.
  The manual patch retry click finished near 1.08 seconds. Automatic, manual
  and minimized patch recovery retained the player and produced version 16.22.
* The synthetic notification driver observed 86 events and 73 presentations
  on DX11 and 85 and 72 on OpenGL during transitions. Phase 2A observed
  86 and 73 for each. Both now received 11 events while minimized with no
  presentation, against 11 and 12 previously. Both countdowns presented
  17 frames then none in the quiet interval, as before.
* As in Phase 2A, the eight invalid-surface samples each lasted just over
  30 seconds with two wakes, two waits and no expired deadlines, redraws or
  presentations. Process CPU counter deltas were 0 seconds on DX11 and
  0.078125 to 0.171875 seconds on OpenGL. These samples establish neither
  zero CPU use nor a performance improvement.
* The coordinator inspected the full Stats and localized Counter views and
  review sheets covering all 143 PNGs. Of these, 96 matched Phase 2A bytes.
  Differences included 31 preferences images with diagnostic paths or process
  IDs, four changing counter labels, and eight dialog shading changes.
  Three raised OpenGL 200% views differed only in rows 0–126 outside the
  screen at client origin y = -127. The displaced-release image also differed
  by two other pixels. The checkbox remained empty and the revealed check
  matched. The mechanism behind the offscreen readback remains unresolved.

### Supplemental native Stats checks

The standard groups exercise synthetic notices and static Stats views.
Two additional offline launches used the same sealed executable with
`--stats-test` and `--stats-test-opengl`. Both exited 0. A local driver
used the existing fixture helpers to click Refresh ranked four times per
backend, pressing Enter each time to release the worker. The first two
results were held across simulated reconnects. The current player saw
a timeout and explicitly retried. Both windows rejected the delayed
success and error after the current success. The final frame retained
`Current#TEST` and Gold with neither loading nor error. All 18 captures
were visually checked. Both workers joined and isolated preferences
were unchanged. The delivery path used actual native events with
scripted responses. No live account or provider was involved.

## Review and limits

The two independent read-only GPT-6.3 Astra xhigh reviews checked ownership
and behavioral equivalence. The coordinator ran GPT-6.3 Astra Max in a fresh
local Windows session with Codex CLI 0.179.0 and PowerShell 7.6.11.
Initial review caught an unused receiver remaining open in the patch-only
adapter and malformed test arguments reaching ordinary startup. The final
adapter consumes the inbox and the CLI reserves the test prefix. Prequeuing
the first job removes a timeout race in the disconnect test. The native
fixture requires both rejections, the current player and rank, no remaining
error or loading, and successful worker termination. Cancellation invalidates
obsolete results. An in-flight HTTP call may still finish.

The [existing limitations](phase1-verification-matrix.md) remain, including
mixed-monitor DPI, older Windows, automatic graphics fallback, capture
effectiveness, terminal-empty Honor ballots and live service compatibility.
No package was created. Hosted native bootstrap and Desktop were **NOT RUN**.
Hosted Core remains **DEFERRED / NOT RUN**. Public release is **UNQUALIFIED**.
