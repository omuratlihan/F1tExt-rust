# Phase 1.7A — Windows redraw scheduling and DPI

**COMPLETE for local Windows offline acceptance, 17 December 2026.**
The zero-area redraw loop reproduced on real minimize and on a synthetic
invalid surface. With continuous drawing enabled, the measured median
fell from 26.844 CPU seconds in roughly 30 seconds to below the counter's
resolution while minimized. Ordinary idle already waited. The window now
uses the native display scale, with verified pointer and modal interaction
on Direct3D 11 and OpenGL.

## Starting point and scope

The original branch was `fix/f1text-honor-postgame` at
`3821ce2184c44e4302204b5928af6a6a9b04aa29` in
[omuratlihan/F1tExt-rust](https://github.com/omuratlihan/F1tExt-rust).
The [Phase 1.6 report](phase1.6-honor-postgame-protocol-review.md) and
`target/phase1.6-c78a5803000b/final/` were checked before staging. The old
verifier passed for 35 inputs, 7 reviewed files, 56 screenshots and 139
records. Both test lists contained 139 names. Rechecking the ten earlier
body changes covered partial ballots, per-recipient acknowledgement,
manual waiting, ambiguous writes, retry bounds and rearming. There were
113 unchanged bodies from Phase 1.5. No test from either group was removed.

The only local commit was
`e64b60e1eb3ec416d919dbe795523c8cf828cc81`,
`fix: preserve honor and postgame lifecycle and ambiguous outcomes`.
Its parent is the starting SHA. Its tree is
`9bc8aad99d8ad5a37ceb61e280c91e21a53155a9`. It includes exactly
`src/honor.rs`, `src/lcu.rs`, `src/main.rs`, `src/postgame.rs`,
`src/ready.rs`, the roadmap and the Phase 1.6 report. The index and
working tree were clean immediately afterwards. The new local branch
`fix/f1text-window-performance` points to this checkpoint.

All new evidence paths below are relative to the ignored directory
`target/phase1.7a-a8947eb46110/`. See `baseline/checks.log`,
`baseline/checkpoint.log`, `baseline/approved-blobs.txt` and
`baseline/tools.log`. The verified machine ran Windows 11 Pro x64
26H2 build 26300.10251, Rust/Cargo 1.100.1, Clippy 0.1.100,
`x86_64-pc-windows-msvc`, MSVC 19.52.37029, SDK 10.0.26100.0,
vcpkg 2026-11-30 and FreeType 2.15.0 with static CRT and
`x64-windows-static`. No dependency, build script, compiler option or
system setting changed.

## Reproduction and correction

The line numbers in this table refer to `src/main.rs` at the checkpoint.

| Path | Checkpoint behavior and evidence | Decision |
| --- | --- | --- |
| Startup, 429–447 and 822–847 | A hidden physical-size window is created, the renderer selected and the window shown. winit reports 1.25 here. The platform was locked to 1.0. The local DX11 viewport and scissors also assumed one device pixel per UI unit. | Use logical geometry for interactive startup and reset. Attach the effective scale to the final window. Filter events belonging to any discarded window. |
| Resize and redraw, 1129–1168 | The old resize path rejected zeros. A zero client area returned before `frame_time` advanced. Ordinary event-driven idle had no render deadline. | Read current physical dimensions and visibility before rendering. Skip a zero dimension, hidden window or minimized window. Coalesce resizes and resize the surface only when its nonzero physical dimensions actually change. |
| Continuous or timed animation, 1440–1452 | A due redraw also left the same expired `WaitUntil` in place. With no valid frame, each immediate wake requested another redraw. `bench/probe03/` observed 22,869 expired waits and no presents in about a second on actual minimize. | Keep the 16,667 µs continuous interval and 125 ms UI interval. Drop render deadlines when drawing is impossible. A due request posts a redraw and waits for its event or the earliest other timer. An ordinary resize or restore requests redraw immediately. |
| Draft timer, 1446, `src/stats.rs` 705–714, `src/ui.rs` 633–637 | A repeated sample can retain its old deadline. The visible text saturates at zero. Checking only presence sustained 24 presentations over three seconds after a simulated expiry. | Schedule at most until the first frame at or after expiry. A caret or continuous rendering can still need frames. No client timing changed. |
| Background work, 849–1123 and 1377–1476 | Proxy events deliver worker results independently of painting. Save debounce, patch reply checks and retry, eligible pending reports and smoke deadlines need wakeups. | Keep processing them in `AboutToWait` even when minimized. Only schedule a patch deadline where polling is eligible. An expiry during the callback may service background work on the next turn. The smoke timeout requests exit and polls for that exit turn only. |
| Focus, recovery, shutdown | Ordinary focus loss can leave a visible window. Close can require a save decision. | Keep focus separate from drawability. Preserve pending decisions and worker ownership. Destroy invalidates window evidence. Existing close, exit and join paths remain. Drop the fixture stop sender before joining its local worker after loop return. |

The candidate changes [main.rs](../src/main.rs) at startup, window event
handling, redraw and the wait decision. [window_state.rs](../src/window_state.rs)
contains the small scheduling and geometry functions and their tests.
[window_fixture.rs](../src/window_fixture.rs) implements only the explicit
offline diagnostic. [imgui_impl_dx11.cpp](../native/imgui/imgui_impl_dx11.cpp)
scales viewport dimensions and clip offsets. The remaining files are
this report and the [roadmap](rust-migration-roadmap.md).

### Platform contracts checked on 17 December 2026

- [winit 0.30.13 control flow](https://docs.rs/winit/0.30.13/winit/event_loop/enum.ControlFlow.html),
  [window operations](https://docs.rs/winit/0.30.13/winit/window/struct.Window.html)
  and [pixel units](https://docs.rs/winit/0.30.13/winit/dpi/index.html)
  distinguish waits, redraw events and logical versus physical units. The
  exact Windows source `platform_impl/windows/event_loop.rs` 382–385,
  695–703, 1397–1417, 1692–1725 and 2216–2292 shows the zero-time return,
  WM_SIZE handling, duplicate cursor suppression and DPI change ordering.
  `window.rs` 147–157 posts an internal paint. A resize event and a later
  current client rectangle can describe different instants.
- Microsoft documents [WM_SIZE](https://learn.microsoft.com/en-us/windows/win32/winmsg/wm-size)
  and [IsIconic](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-isiconic).
  Minimize and a zero area are checked independently. winit still reported
  visible while the test window was iconic.
- [High-DPI desktop guidance](https://learn.microsoft.com/en-us/windows/win32/hidpi/high-dpi-desktop-application-development-on-windows)
  and [WM_DPICHANGED](https://learn.microsoft.com/en-us/windows/win32/hidpi/wm-dpichanged)
  describe per-monitor changes. winit's `windows/dpi.rs` tries per-monitor
  v2 first with earlier fallbacks. The application adds no awareness call.
  The controller checked [process](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getdpiawarenesscontextforprocess)
  and [window](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getwindowdpiawarenesscontext)
  contexts using context equality. Both were PMv2. This also identifies
  the creating thread's context at window creation. The controller used a
  temporary thread context for measurement and restored it. No direct
  inspection of the target thread's later context was performed.
  [GetDpiForWindow](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getdpiforwindow)
  returned 120.
- For imgui / imgui-sys 0.12.0 and imgui-winit-support 0.13.0, the matching
  Cargo registry source was used. In `src/lib.rs` 66–95, 163–188 and
  226–229, Locked ignores subsequent scale events but maps cursor positions
  through its selected factor. At attach its initial size conversion can
  combine the native scale and the override twice. The application sets
  logical display dimensions directly after attach and before each frame.
  Web retrieval of the exact [platform source](https://docs.rs/imgui-winit-support/0.13.0/src/imgui_winit_support/lib.rs.html),
  [ImGui IO](https://docs.rs/imgui/0.12.0/imgui/struct.Io.html) and
  [winit event](https://docs.rs/winit/0.30.13/winit/event/enum.WindowEvent.html)
  pages returned errors. The corresponding local files are identified in
  `baseline/dependency-files.csv`.
- [imgui-glow-renderer 0.13.0](https://docs.rs/imgui-glow-renderer/0.13.0/src/imgui_glow_renderer/lib.rs.html)
  already scales its viewport and scissors. [glutin 0.32.3](https://docs.rs/glutin/0.32.3/glutin/surface/trait.GlSurface.html)
  requires nonzero resize dimensions. glow 0.14.2 and glutin-winit 0.5.0
  are unchanged. The existing D3D11-first startup and GL fallback still
  select the renderer before normal event handling.

### Coordinates and resource lifetime

The framebuffer and swapchain use physical pixels. Logical dimensions and
pointer coordinates are physical values divided by the current factor.
winit chooses the new inner size on native DPI changes, normally preserving
logical dimensions for a restored window. The code reattaches on scale
changes and retains the last physical pointer across leave or focus changes.
A same-pixel move may be suppressed even on re-entry. Reprojecting that
point avoids using coordinates from the previous factor. Invalid scale
input falls back to the previous valid factor. A later resize supplies
physical dimensions again. No multiplication of previous style values
or application-level mouse scaling on ordinary moves occurs.

The minimum 765 × 500, default 785 × 522, reset and saved `rustWindowSize`
are logical in interactive use. The existing two-integer format has no
stored original DPI. An old explicit physical size is interpreted as the
same number of logical units, so a window can grow on the first high-DPI
launch. This preserves layout space. Subsequent saves round physical size
back to logical units and skip maximized, invalid and unchanged sizes.
There is no migration write. Existing scripted windows retain their fixed
1.0 coordinate contract for repeatable captures and clicks. The new
offline window starts at native scale.

The 13-pixel base atlas, FreeType fallbacks, logical style, font scale
and projection stay fixed. Only the final viewport and scissor mapping
apply framebuffer scale. Text can soften on enlargement. This avoids
building or replacing textures during a DPI change. `src/graphics.rs`
uploads once, releases CPU input and texture bytes after upload and
retains the context and GPU resources for their existing lifetimes.
The atlas signature in `src/font_cache.rs` includes executable metadata
and fallback names, sizes and times. DPI changes no raster input in this
design. There is no new cache field, format or migration. Existing size,
glyph, metadata and checksum checks remain.

## Measurement design

| Artifact | SHA-256 |
| --- | --- |
| Verified Phase 1.6 executable and clean checkpoint rebuild | `EBF391601D9CB6273F63F23E9AB055FBAC89EA0F0038237242DB86FF1A1828BF` |
| B, instrumented checkpoint | `4EC34640A3DB4B0D7CBE4163352BF01434ACE7C7CE94B3374F09D336985C71F2` |
| C, delivered release | `08A1F4D8FAD7F6C0DF5B326972B2EF6706CD59629B1283BBACA51E7B23B1DA0F` |

`baseline/verified-phase1.6.exe` and `baseline/checkpoint.exe` are separate
copies. `cargo build --release --locked` exited 0 for the clean checkpoint
and the instrumented build. Reconstruct B from the checkpoint with
`baseline/fixture.patch` plus `baseline/window_fixture.rs`, or use the
retained `baseline/main.rs`. `baseline/measured.exe` and
`baseline/instrumented.csv` preserve the measured build. The comparison
uses instrumented offline windows. It does not measure the overhead of a
running League client or a live account.

Both variants run the actual event loop, window, ImGui, D3D11 rendering,
swapchain presentation and worker proxy. `--window-test` accepts only
`idle`, `continuous`, `active` or `opengl`. It bypasses preference loading,
client construction, automation and setting changes. Each process gets a
fresh working directory and isolated APPDATA and LOCALAPPDATA. The
controller matches title, process and HWND before messaging. The worker
uses a 100 ms channel timeout and sends numbered local notices. Its actual
delivery count is recorded. No polling worker runs for idle or continuous.
The only fixture source difference between B and C forwards unrelated
named-key releases and repeats to ImGui in C. The benchmark uses only
fixture keys. Workload, sampling hooks and counters are equivalent.

| Inputs | Workload |
| --- | --- |
| F1 before each steady run | Normalize to a 765 × 560 physical client, internal scale 1 and identical layout on the single native 125% display. C initially opens at 956 × 700. Startup and switching are outside the sample. |
| idle / minimum | Unchanged visible content or actual minimize of the same idle workload. |
| continuous / mincontinuous | Existing continuous pacing visible or actually minimized. Minimized continuous uses SW_SHOWMINNOACTIVE and verifies IsIconic plus an empty client area. |
| zero | Continuous mode, F5 supplies a synthetic 0 × 0 client size to the drawability check while the real window stays visible. |
| active | Fixed local worker workload with normal proxy events and requested draws. |
| F6, F8, F9 | Inject a two-second draft deadline for a separate transition check, start counters, end counters. F2–F4 are synthetic scale controls. No steady-state screenshot or frame-by-frame console output. |

The machine had 32 logical processors and one 1920 × 1080 display
(1920 × 1020 work area). [GetDeviceCaps](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-getdevicecaps)
reported 360 Hz. The Balanced power scheme was queried before and after
rounds. Power, display, priority, security and global timer settings were
left alone. Background activity was uncontrolled. CPU is the change in
[process CPU time](https://learn.microsoft.com/en-us/dotnet/api/system.diagnostics.process.totalprocessortime?view=net-10.0)
over a monotonic [Stopwatch](https://learn.microsoft.com/en-us/dotnet/api/system.diagnostics.stopwatch?view=net-10.0)
interval. Core-equivalent percent is 100 × CPU seconds / wall seconds.
Machine percent divides that value by 32. A zero delta means no increment
was observed at the available counter resolution.

The driver samples the process at the two boundaries and sends one pair
of counter commands. `NewEvents` counts event-loop turns. They can include
OS and input events and do not count hardware wakeups. Expired counts are
`AboutToWait` decisions whose deadline was already reached at inspection.
Redraw events can be skipped before presentation. Working set is sampled
at the boundaries. The external wall interval and the fixture's internal
counter interval are both recorded. The raw process CSV uses local decimal
commas and the fixture output uses decimal points.

### Samples and exclusions

Run PowerShell from the repository root and set
`$e = 'target/phase1.7a-a8947eb46110'`. Each entry point was called as
`pwsh -NoProfile -File "$e/<name>.ps1"`. The drivers create fresh
directories. Use a new evidence root for a repeat. Copy the drivers,
the two executable seals and the instrumented baseline there. Load
`rounds.ps1` and call `Start-WindowRound B 1`, then C 1, B 2, C 2,
B 3, C 3. The current release file must match `binary.sha256`.
`desktop.ps1` contains the HWND checks and the exact child arguments.

The actual order was B1, the replacement baseline for minimized
continuous, C1, B2, C2, B3 and C3. Each accepted run uses a new process,
a five-second warmup after preparing the window, and a requested 30.15 s
measurement. Samples, actual durations, working sets and counters are in
`bench/measurements.csv`, `bench/<run>-<scenario>/process.csv`,
`actions.log` and `stdout.log`. `summary.ps1` checks the counters,
wall and internal durations, build and environment. `final/samples.csv`
holds the accepted records. Keep decimal precision from the CSV for
recalculation. Each summary reports the median and [minimum–maximum]
over three runs per version and workload.

- The first two short probe attempts failed at HWND readiness and
  redirected file access. The first child was closed by its verified
  PID, path and title. The third probe read logs after exit and passed.
  These engineering probes have no steady-state weight.
- `before.ps1` exited 0, but B1-mincontinuous restored before sampling.
  Its CSV flag records intent. The actual client was 765 × 560 with
  1,758 presents. The condition check was corrected to test the entire
  minimize predicate. B4 restored before the start and B5 during the
  sample. `after-b1.ps1` and `b5.ps1` exited 1. B5 retained the separate
  successful transition run. `b6.ps1` exited 0 with an actual minimized
  window and supplied the first valid minimized continuous baseline.
- C1-continuous minimized during measurement. Its replacement is C11.
  B2-mincontinuous restored and minimized again, with 42 presents.
  Checking boundaries alone would have accepted it. `remaining.ps1`
  exited 1 on the invalid state. `resume.ps1` preserved that trace and
  replaced it after reviewing the intervening resize. B12 failed the
  start check. B22 stayed minimized. The cause of the desktop state
  changes was not established. A run that actually changed state
  cannot stand in for a steady-state sample.

### Measured results

`resume.ps1` exited 0. All 36 accepted measurements lasted
30.147272–30.171675 s (median 30.160614 s), after 5.000813–5.022277 s
of warmup. The machine-wide denominator is 32 logical CPUs. The tables
use the scenario names above and sample order from the CSV.

| Scenario and build | Raw CPU seconds | CPU seconds | Core-equivalent % | Machine % |
| --- | --- | --- | --- | --- |
| idle B | 0.000000, 0.000000, 0.000000 | 0.0000 [0.0000–0.0000] | 0.000 [0.000–0.000] | 0.0000 [0.0000–0.0000] |
| idle C | 0.000000, 0.000000, 0.000000 | 0.0000 [0.0000–0.0000] | 0.000 [0.000–0.000] | 0.0000 [0.0000–0.0000] |
| minimum B | 0.000000, 0.000000, 0.000000 | 0.0000 [0.0000–0.0000] | 0.000 [0.000–0.000] | 0.0000 [0.0000–0.0000] |
| minimum C | 0.000000, 0.000000, 0.000000 | 0.0000 [0.0000–0.0000] | 0.000 [0.000–0.000] | 0.0000 [0.0000–0.0000] |
| continuous B | 1.609375, 0.859375, 1.359375 | 1.3594 [0.8594–1.6094] | 4.508 [2.849–5.336] | 0.1409 [0.0890–0.1667] |
| continuous C | 1.265625, 1.218750, 1.687500 | 1.2656 [1.2188–1.6875] | 4.196 [4.040–5.596] | 0.1311 [0.1262–0.1749] |
| mincontinuous B | 28.031250, 26.593750, 26.843750 | 26.8438 [26.5938–28.0312] | 89.013 [88.156–92.908] | 2.7817 [2.7549–2.9034] |
| mincontinuous C | 0.000000, 0.000000, 0.000000 | 0.0000 [0.0000–0.0000] | 0.000 [0.000–0.000] | 0.0000 [0.0000–0.0000] |
| zero B | 26.984375, 27.328125, 26.484375 | 26.9844 [26.4844–27.3281] | 89.494 [87.824–90.606] | 2.7967 [2.7445–2.8314] |
| zero C | 0.015625, 0.000000, 0.000000 | 0.0000 [0.0000–0.0156] | 0.000 [0.000–0.052] | 0.0000 [0.0000–0.0016] |
| active B | 0.375000, 0.406250, 0.312500 | 0.3750 [0.3125–0.4062] | 1.243 [1.036–1.347] | 0.0389 [0.0324–0.0421] |
| active C | 0.156250, 0.203125, 0.390625 | 0.2031 [0.1562–0.3906] | 0.673 [0.518–1.295] | 0.0210 [0.0162–0.0405] |

| Scenario and build | Loop turns | Expired waits | Redraw events | Presents | Notices | End working set, MiB |
| --- | --- | --- | --- | --- | --- | --- |
| idle B | 4 [1–23] | 0 [0–0] | 0 [0–0] | 0 [0–0] | 0 [0–0] | 62.0 [61.9–62.0] |
| idle C | 1 [1–10] | 0 [0–0] | 0 [0–0] | 0 [0–0] | 0 [0–0] | 62.0 [62.0–62.0] |
| minimum B | 2 [1–10] | 0 [0–0] | 0 [0–1] | 0 [0–0] | 0 [0–0] | 62.1 [62.0–62.1] |
| minimum C | 1 [1–26] | 0 [0–0] | 0 [0–0] | 0 [0–0] | 0 [0–0] | 61.9 [61.9–62.0] |
| continuous B | 3548 [3537–3598] | 1752 [1744–1766] | 1766 [1752–1824] | 1766 [1752–1824] | 0 [0–0] | 62.3 [62.1–62.3] |
| continuous C | 3555 [3537–3831] | 0 [0–1] | 1763 [1756–1765] | 1763 [1756–1765] | 0 [0–0] | 62.3 [62.2–62.3] |
| mincontinuous B | 1538611 [1333929–1694008] | 1538611 [1333929–1694008] | 1538611 [1333929–1694008] | 0 [0–0] | 0 [0–0] | 62.1 [62.1–62.3] |
| mincontinuous C | 2 [1–22] | 0 [0–0] | 0 [0–1] | 0 [0–0] | 0 [0–0] | 62.5 [62.2–62.5] |
| zero B | 1692584 [1300958–2349917] | 1692584 [1300958–2349917] | 1692584 [1300958–2349917] | 0 [0–0] | 0 [0–0] | 62.3 [62.2–62.4] |
| zero C | 29 [1–232] | 0 [0–0] | 0 [0–1] | 0 [0–0] | 0 [0–0] | 62.2 [62.0–62.3] |
| active B | 827 [579–973] | 0 [0–0] | 280 [280–360] | 280 [280–360] | 279 [278–280] | 62.3 [62.3–62.5] |
| active C | 568 [561–572] | 0 [0–0] | 280 [272–282] | 280 [272–282] | 280 [272–282] | 62.5 [62.4–62.5] |

The clear improvement is confined to an invalid surface with an active
render timer. The minimized median fell from 26.844 process CPU seconds
to no observed increment. In the synthetic case one candidate run recorded
0.015625 s. None of those six candidate runs had an expired wait or a
presentation. Plain idle was already inexpensive. Visible continuous
presentation counts stayed close. One of 3,000+ turns in C3-continuous
observed an expired deadline. A future deadline can pass between choosing
a wait and inspecting it. There was no sustained sequence. The total
presentation count stayed in range. Aggregate counters cannot rule out
individual frame stalls.
The visible CPU ranges overlap. The active fixture delivered 272–282
notices across the two builds. B2-active included 360 presents for 279
notices. Extra window events can also request frames. This sample and
all observed outliers that stayed in the intended state are included.
The small sample and background activity do not support a broader
visible-mode speedup claim. There is no observed material regression.

### Restore, worker and timer evidence

`bench/B-transitions/` and `bench/C-transitions/` contain the real
WM_SIZE, IsIconic, redraw and worker records. Each window completed
four minimize/restore cycles interleaved with physical resizes.
The time from a nonzero restore resize event to return from the first
successful present was 4.202 ms [3.610–6.166] for B and 2.926 ms
[2.502–3.070] for C. These small samples exclude the OS animation,
time before event delivery and display scanout. They give no latency
guarantee. The candidate's worker counts at the first restore frames
were 8, 26, 44 and 62. The active workload produced 72 notices and
64 presentations over the 8.045 s transition interval. In a separate
1.255 s minimized segment it handled 12 more notices and 12 redraw
events with no presents. Closing while still minimized with the worker
running exited 0. `native.png` and `restored.png` show updated content.

`bench/B-draft/stdout.log` and `bench/C-draft/stdout.log` show 20 and
17 presentations respectively in the initial ~2.4 s windows for
the injected two-second timer. In the following ~3 s the counts were
24 and 0. This checks scheduling through the real event loop. The
inert window does not render a live champion-select countdown.
The deterministic test checks the last tick specifically.

### DPI and interaction evidence

The controller sends WM_MOUSEMOVE and button messages in physical client
coordinates to the PID-checked test window. It uses PrintWindow on that
window's client area for visual inspection. The checkbox and dialog launcher
are inert. The modal uses the actual preference-recovery UI with a fixed
message and no write. Keys F1–F4 select inputs to the same scale handler
and request a physical resize. This tests renderer and input behavior on
Windows. It cannot establish native cross-monitor event ordering.

| Source | Effective scale | Physical client | Logical display | D3D11 result |
| --- | ---: | ---: | ---: | --- |
| Native startup | 1.25 | 956 × 700 | 764.8 × 560 | Checked and canceled |
| F1 | 1.00 | 765 × 560 | 765 × 560 | Unchecked and canceled |
| F2 | 1.25 | 956 × 700 | 764.8 × 560 | Checked and canceled |
| F3 | 1.50 | 1148 × 840 | 765.33 × 560 | Unchecked and canceled |
| F4 | 2.00 | 1530 × 1120 | 765 × 560 | Checked and canceled |
| Return F1 | 1.00 | 765 × 560 | 765 × 560 | Unchecked and canceled |

`integration-start.ps1` completed the transition checks but exited 1
after the first input sequence missed both final clicks. The checked
box remained in `bench/C-dpi/step-6-modal.png`. No cause was established
from those messages. `second-dpi.ps1` exited 0 after positioning a fresh
window from the same executable near the top of the work area and
repeating the target coordinates at checkbox down and up. Each run used
one window throughout its scale sequence. All six toggles and six cancels
are in `bench/C-dpi2/stdout.log`. The restored 1.0 layout and the modal
were inspected. At 2.0 the client is taller than the work area. The
captured client image and control interactions verify that surface,
without demonstrating that the entire window fits on this monitor.

## Regression and integrity checks

The full test name lists and hashes are in `final/debug-tests.txt`,
`final/release-tests.txt` and `final/original-test-bodies.sha256`.
`coverage.ps1` compared the 139 prior names and LF-normalized bodies
against HEAD. All were retained unchanged. Four new tests in
`window_state::tests` cover the following contracts.

| Test | Evidence |
| --- | --- |
| `expired_frames_wait_for_paint_and_plain_idle_needs_no_surface_query` | Future continuous cadence, a due request, a late request and passive idle |
| `invalid_surfaces_drop_frame_deadlines_but_keep_the_earliest_background_work` | Zero axes, minimized and hidden states, restoration, all four timer slots and competing work |
| `draft_expiry_draws_zero_once_without_stopping_caret_or_continuous_frames` | End between ticks, retained expired sample and independent frame needs |
| `repeated_scales_round_trip_saved_geometry_and_reproject_the_physical_pointer` | Repeated scale sequence, physical/logical size, a stationary pointer and invalid factors |

| Final command | Exit and result |
| --- | --- |
| `cargo fmt --all --check` | 0 |
| `cargo clippy --all-targets --locked -- -D warnings` | 0, zero findings |
| `cargo test --locked window_state::` | 0, 4 passed |
| `cargo test --locked` | 0, 143 passed, zero failed or ignored |
| `cargo test --release --locked` | 0, 143 passed, zero failed or ignored |
| `cargo build --release --locked` | 0 |
| `pwsh -NoProfile -File "$e/coverage.ps1"` | 0, no differences in the preceding tests |

Intermediate Clippy runs exited 101 for a CursorLeft pattern and an
untyped logical-size conversion in the new test. Both were corrected.
An intermediate release test run also exited 101. The two failures
in `client_performance` involved an invalid backup and an unexpected
mock call in the invalid-backup case. Their temporary directories use
a PID and wall-clock timestamp (`src/client_performance.rs` 207–225).
A simultaneous timestamp collision is plausible, but the run did not
record the generated names. The original log is in
`bench/pre-review/release.log`. No backup behavior, tests or expectations
were changed. The final ordinary parallel runs passed.

### Additional checks on the final executable

`cargo test --locked -- honor:: postgame::` exited 0 with all 40
controlled tests passing. `cargo test --release --locked client_performance::tests:: -- --test-threads=1`
also exited 0 with five passes, including both earlier failures.
`final/results.log` includes successful and superseded command results.

All desktop tests were offline with isolated settings. `integrate.ps1`
ran the drivers individually. See `regression.log`, `final/windows.log`
and each child directory for actual arguments, outcomes and images.
The driver returns independently of individual checks. The following
results use the child exits.

| Command or driver | Evidence |
| --- | --- |
| `--capture-layout <output.ppm> --no-font-cache` | Exit 0, normal synthetic Stats on Direct3D 11, 765 × 560. `layout/stats.png` and PPM SHA-256 `7F81FBEA6FC4405ADB0324FD7EE14BEE078A99F8D67F1F75E043578603A670E1` match Phase 1.6. |
| `--preferences-test` | Three established workflows plus `confirm-escape.ps1`, all exit 0. Cancel, repeated close, Escape, failed retry, explicit discard, writable recovery and unknown-field preservation verified. |
| `--patch-test` | Automatic and manual retries both exit 0. Each delivered the fixture response and issued one fixture lookup. |
| `--capture-automation <case> <output.ppm>` | Nine exits 0 for ack, confirmed, reject, unknown, stale, instant, late, ban and chat. Two additional exits 0 for honor-lost and lobby-lost. The latter display injected uncertainty. Worker coverage is provided separately by the 40 tests. |
| `--bot-test` | Exit 0. One valid simulated POST and no invalid POST. |
| `--capture-state-test <case>` | Five exits 0 for off, rejected, unavailable, removal and mismatch with simulated Windows outcomes. |
| `invalid.ps1` and `window-guard.ps1` | Both exit 0. Missing, invalid and mixed arguments each exited 1 as expected without entering normal startup. |
| `pointer.ps1` | Exit 0. After WM_MOUSELEAVE and a scale switch, the same physical 600,408 did not toggle. The corrected 750,510 toggled once at logical 600,408. Two successive Escape cancels worked. Four requested redraws at synthetic zero produced no presents. `bench/pointer/restored.png` shows the selection after recovery. |
| `timers.ps1` and `timer-retry.ps1` | Initial script exited 1 after the patch window unexpectedly restored. The preceding autosave succeeded with the window still iconic after 559 ms. It saved 825 × 557, the edit and the unknown key. Fresh patch and close-recovery fixtures exited 0 on repeat. `min-patch/` shows one recovered lookup across minimize. Enter was posted while minimized and processed by the UI on redraw. The exact instant the retry entered the queue was not instrumented. `hidden-recovery/` shows the restored dialog and Cancel. |
| `--window-test opengl` | `gl.ps1` exited 0. Six checkbox changes, six modal cancels and all six surface configurations verified in `bench/C-gl/`. Actual OpenGL was explicitly selected. No forced D3D initialization failure was tested. |
| `cache.ps1` | Exit 0. `--capture-layout <output.ppm>` built the 8,821,356-byte isolated atlas, then loaded it warm. A changed checksum and a three-byte header both caused safe rebuilds. `--capture-layout gl.ppm --opengl` loaded the warm cache. All five PPMs matched the normal Stats hash. |

### Screenshot comparison

`compare.ps1` exited 0. `final/compare.csv` covers all 56 prior images.
44 matched byte for byte, including the complete non-preference set.
The 12 differences were inspected in the preference fixtures.
`final/pixel-comparison.log` gives changed pixel counts and bounds.
Fixture directory names, line wrapping and temporary PIDs change the
diagnostic text. Two other observations matter.

1. The original Phase 1.6 `preferences/escape.png` had no checkmark and
   no pre-Escape image to explain it. That historical discrepancy remains
   unresolved. Its separate follow-up recorded 0, 33 and 33 white pixels.
   This run added `preferences/before-escape.png`. It and
   `preferences/escape.png` are identical, with 33 pixels each. The
   independent `prefs-check/` sequence again recorded 0, 33 and 33.
   The malformed ten bytes and original modification time were preserved.
2. `prefs-check/dialog.png` had a different background shade. The locked
   Dear ImGui code advances `DimBgRatio` using frame delta. With the same
   candidate and no preference logic changes, controlled extra paint events
   changed neutral background intensity from 43 to 71 in both
   `dialog-shade/` and `hidden-recovery/`. The earlier comparison was
   43 versus 0. This is consistent with capturing different animation
   frames. The controls, error and cancel behavior remained available.
   See `final/shading.log`.

The inspection sheets in `inspection/` cover the original-resolution
captures in this run, including failed attempts. Key frames were also
checked at full size. A synthetic 2× image extends beyond the physical
work area. No image proves a real mixed-monitor transition.

## Review and limitations

This continued the local Windows session. The primary session reported
`gpt-6.3-astra` with `max` reasoning. Two independent read-only agents
were launched with `gpt-6.3-astra` and `xhigh`. Reviewers inspected the
baseline before implementation and the candidate and raw evidence after
the corrections.

- The loop reviewer identified the conditional wait failure, retained
  timer and need to measure the actual client rectangle. The final review
  recalculated all 36 samples, including the rejected-run substitutions,
  and found no scheduling or shutdown blocker. The widest difference
  between counter and external intervals was about 1.41 ms. The single
  visible expired observation and extra B2 active frames remain included.
  The minimized patch timing qualification above follows that review.
- The DPI reviewer identified the missing DX11 scale and a stale-pointer
  risk across cursor leave. Both reviewers found that the initial fixture
  consumed unrelated named-key releases. The final build retains the
  physical pointer across leave and forwards unrelated key releases.
  Same-pixel and repeated Escape tests exercised these corrections.
  The final review checked both renderers, all ten inspection sheets,
  the atlas rebuilds, checkbox pixels and dialog shading. There was
  no unresolved blocking finding from either reviewer.

Only the single native 125% display was available. Older Windows, true
mixed-DPI monitor moves, actual HWND reuse and the automatic fallback
after a renderer failure remain unverified. Phase 1.6 did not establish
OpenGL. The explicit OpenGL results here apply only to the tested local
configuration. No live League access, real user data changes, capture
setter, recording effectiveness or account actions were tested. Terminal
empty Honor ballots remain ambiguous and the conservative wait is
unchanged. No new network paths, capabilities, dependencies or global
settings were introduced.

### Delivery integrity

`final/tested-sources.csv` binds the 37 final build inputs and has SHA-256
`A120FB5530B948057679C33B263B24BD127AECA7AC844089F87DFD67DE41EABA`.
`final/reviewed-files.csv` covers the six delivered paths,
`final/screenshots.csv` covers saved PNGs including inspection sheets,
and `final/records.csv` covers other recorded artifacts.
`final/seals.csv` holds all four manifest hashes. From the repository
root, `pwsh -NoProfile -File "$e/verify.ps1"` rechecks them without
rebuilding or changing the evidence. `record.ps1` is the producer and
should not be used to validate a changed tree.

`git diff --check` exited 0. For each of the three new files,
`git diff --no-index --check -- /dev/null <file>` exited 1 for a new
file with no whitespace diagnostic. UTF-8, final newline, conflict
markers and local document links also passed. The index is empty. The
modified roadmap, DX11 backend and main module plus the new report,
fixture and state module are unstaged. No push, merge or publication.
