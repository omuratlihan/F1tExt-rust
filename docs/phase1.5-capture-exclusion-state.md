# Phase 1.5 · Windows capture preference and recovery

**COMPLETE for the local Windows and offline checks.**
Settings now shows the preference, the last Windows request
and any value returned for this window. Startup failures remain visible.
The validation covers reporting and recovery. Capture effectiveness was
never tested.

## Checkpoint and baseline

The local `fix/f1text-bot-difficulty` checkpoint is
`840de6774a1133a05a800e5017ae793cbfcad909`, parent
`92fde186002706ab1af645585d83d87442123328`. Its subject is
`fix: validate server-advertised bot difficulties and lobby context`.
The staged blobs matched the reviewed files, the whitespace check passed,
and the committed tree matched the staged tree. The eight paths were
`src/private_room.rs`, `src/private_room/fixture.rs`, `src/game.rs`,
`src/stats.rs`, `src/ui.rs`, `src/main.rs`,
`docs/phase1.4-bot-difficulty-validation.md` and `docs/rust-migration-roadmap.md`.
Both the index and working tree were clean at branch creation.
`fix/f1text-capture-state` starts at that commit.

Before staging, the origin, branch, parent, empty index, six modifications
and two additions matched the expected baseline. All 34 inputs and the
release SHA-256 `AD851F86F3E83FB2B9D565C8B451048A3910A17741CB0CAB3F6B0362D4683787`
matched `target/phase1.4-a2b593d9eace/`. Both prior logs had the same
114 passing tests. The [Phase 1.4 report](phase1.4-bot-difficulty-validation.md),
build results, Stats hash, bot transcript, nine automation runs and both
pairs of recovery logs agreed.

All paths to new local evidence below are relative to the ignored directory
`target/phase1.5-1799c012e7e3/`. See `baseline.log`, `approved.csv`,
`approved-blobs.txt` and `checkpoint.log`. Earlier evidence remains intact.

## Reproducing the defect

At the checkpoint, `src/main.rs:414–435` loaded preferences and constructed
the window. Lines 766–768 discarded the return value when applying a saved
On choice. The checkbox in `src/ui.rs:2393–2397` always reflected
`prefs.stream_proof` and its help claimed the program was hidden in
recordings and screenshots. The separate click handler in
`src/main.rs:1208–1220` retained the preference on failure and sent a
generic error to a shared status string. Other actions could replace it.
`src/windows_ops.rs:48–66` checked the setter return without collecting an
error code or a readback. Both success and rejection at startup produced
the same display.

Before editing production code, `before.ps1` took the startup and checkbox
blocks verbatim from the checkpoint. It compiled `before.rs` with
`rustc --edition 2024 --test` (exit 0). A stub rejected the one On request,
and a passive UI recorded the label, checkmark and help. Running
`before.exe --nocapture` exited 101 on the missing rejection status.
`reproduction.log` shows a checked “Stream proof” and empty local status.
This was a control-flow probe with a simulated failure. The new Cargo
regression exercises the production state and the interactive case below
exercises the actual ImGui control.

## Windows contract and evidence limits

* [SetWindowDisplayAffinity](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)
  requires the calling process's own top-level window. Both affinity APIs
  target desktop applications starting with Windows 7 and Server 2008 R2.
  This is an API minimum, independent of the Rust application's platform
  requirements. The setting depends on Desktop Window Manager composition
  and applies to a limited set of public Windows mechanisms. It provides
  no DRM or security guarantee.
* The existing On request is `WDA_EXCLUDEFROMCAPTURE` (0x11). Windows 10
  version 2004 introduced that behavior. Earlier systems treat it like
  `WDA_MONITOR` (1), which can leave an empty window in the output.
  Off requests `WDA_NONE` (0). No version or effectiveness is inferred
  from acceptance or a returned number.
* [GetWindowDisplayAffinity](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getwindowdisplayaffinity)
  can read across processes. Microsoft specifies a layered window and
  DWM composition as prerequisites. The app samples only its own window,
  once immediately after each setter call, including a rejection. A
  nonzero BOOL makes the returned DWORD available. A zero BOOL discards
  the output, including its initial zero. Readback has no side effects on
  the preference. There is no periodic check.
* Each BOOL failure goes directly to
  [GetLastError](https://learn.microsoft.com/en-us/windows/win32/api/errhandlingapi/nf-errhandlingapi-getlasterror)
  on the calling thread, including the setter failure before the getter.
  No error is sampled on success. Diagnostics use fixed text, nonzero
  unsigned error codes and at most eight hexadecimal digits for an
  unfamiliar affinity. A missing or incompatible handle skips both calls.
  No paths, handles, account data or OS error strings enter these messages.

**Native observation.** The PowerShell harness identified the neutral
Direct3D 11 child by process ID and main window. Before any clicks, the
final `off` run showed a root window, style `0x16CF0000` without `WS_CHILD`,
and extended style `0x00040110` without
[`WS_EX_LAYERED`](https://learn.microsoft.com/en-us/windows/win32/winmsg/extended-window-styles).
[DwmIsCompositionEnabled](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/nf-dwmapi-dwmiscompositionenabled)
returned S_OK and true to the harness. The harness called
`GetWindowDisplayAffinity` once and received TRUE and 0 on this untouched
window. The checkpoint's neutral preferences fixture returned the same
result. See `settings-off/actions.log`
and `window-probe/actions.log`. The checkpoint preferences fixture performed
its normal close save in its temporary directory.

The observed getter success on this build extends beyond the documented
layering prerequisite. Portable support for this window remains uncertain.
The UI reports only what the getter returned at request time, without
claiming continued validity. No window style or renderer changed.
**No native display-affinity setter ran in these checks.** No capture,
streaming, monitoring or anti-cheat product was tested for effectiveness.

## Runtime behavior and files

* `src/capture.rs` holds one optional pending click and the latest attempt
  for a single window. No attempt, unavailable handle, setter result and
  independent readback result are distinct. Each new attempt replaces old
  evidence. A matching read never erases an operation failure.
* `src/windows_ops.rs` borrows the Win32 handle for the synchronous operation
  on the window thread. `src/main.rs` starts the state after
  `Graphics::new` has selected the final window and before showing it.
  Direct3D initialization can fall back to another window during creation.
  Only the selected window reaches this code. Resize keeps that window.
  There is no in-loop recreation. Destruction of the current window clears
  evidence and pending input and exits the loop. Normal teardown drops the
  state. There is no handle cache to survive reuse.
* `src/ui.rs` preserves the state across a League session reset for the
  same window. A failed request or mismatch shows a persistent inline
  warning above the tabs. Settings uses **Windows capture preference** and
  explains “On asks Windows to exclude this window from supported captures.
  Recording is still possible.” The checkbox shows the in-memory
  preference. The separate line describes the last action and observation.
* `src/preferences.rs` adds a test only. The existing boolean defaults to
  false. An explicit shared `F1tExt/config.JSON` value for `streamProof`
  overrides the legacy `F1tRust/config.json` value for `stream_proof`.
  Runtime evidence is never serialized. The other changed files are this
  report and the [roadmap](rust-migration-roadmap.md).

| Scenario | Checkpoint behavior | Phase 1.5 behavior |
| --- | --- | --- |
| Default Off | Unchecked with no result | No startup call. “Off requested. No request sent to Windows. Setting unverified.” |
| Saved On rejected | Checked with no rejection | Keep On, report failure and any available readback. Unknown if the read also fails. Uncheck to request removal. |
| On accepted without readback | Checked with the hiding claim | “Windows accepted the request.” Readback unavailable and current setting unknown. |
| Matching, different or unfamiliar value | No readback | Report the returned value and compare it to the last request. Monitor only and unfamiliar values differ from 0x11. |
| Explicit enable rejected | Unchecked with a replaceable error | Keep Off and display the failed On request. If the result is uncertain, **Request removal** can send Off directly. |
| Removal rejected | Generic rejection with unchanged preference | State that removal failed. Report fresh evidence or warn that the previous setting may remain. The user can try Off again. |
| Removal accepted | Save Off with no readback | Save the changed preference. Show the readback or uncertainty. Keep removal available if the getter did not return zero. |

Startup never saves a capture result. A live checkbox click is consumed
once outside save recovery. The previous success-only save rule remains.
An accepted change updates the preference and makes one ordinary immediate
save attempt, even when readback differs or fails. Failure of the setter
leaves the old preference in memory, including for later saves. A repeated
Off request while already unchecked cannot enable anything and causes no
extra save. Disk errors use the separate save-error display. If the save
fails, memory holds the new choice and the file may still contain the old one.

Window-size and game edits retain their existing 500 ms debounce. Close
still saves through `SaveState`, cancels pending autosave and presents
recovery if necessary. Cancel returns to editing without a delayed retry.
Exit without saving performs no further write. No render, login change,
timer or save action resubmits a capture request.

## Build and test evidence

The local Windows 11 Pro x64 build was 26300.10251. The installed
`x86_64-pc-windows-msvc` toolchain used Rust/Cargo 1.100.1, Clippy
0.1.100, rustfmt 1.11.0-stable, MSVC 19.52.37029, SDK 10.0.26100.0,
vcpkg 2026-11-30 and FreeType 2.15.0 for `x64-windows-static`.
`+crt-static` stayed enabled. See `final/tools.log`. The vcpkg inventory
needed access to its installed lock file. No package or tool was changed.

| Command from repository root | Exit | Evidence |
| --- | --- | --- |
| `cargo test --locked capture` | 0 | Initial focused check in `work/focused.log`. Nine passed, 114 filtered. |
| `cargo fmt --all --check` | 0 | `final/results.log`. Repeated after correcting the harness to allow an empty output file. |
| `cargo clippy --all-targets --locked -- -D warnings` | 0 | `final/clippy.log`, zero diagnostics |
| `cargo test --locked` | 0 | `final/debug.log`, 123 passed |
| `cargo test --release --locked` | 0 | `final/release.log`, 123 passed |
| `cargo build --release --locked` | 0 | `final/build.log` and `binary.sha256` |
| `git diff --check` | 0 | Tracked paths in `final/integrity.log` |
| `git diff --no-index --check -- /dev/null FILE` | 1 each | Expected difference against an empty file for each addition. Zero whitespace diagnostics. Separate content checks in `final/integrity.log`. |

The final release executable `target/release/f1t-rust.exe` has SHA-256
`D6BA0D1442B693242891DDDEE6CAF223732B2019DCECFE01E787A8DE3FC1F3B5`.
The 35 source and build inputs in `final/tested-sources.csv` include
`src/`, `native/`, `.cargo/`, `build.rs`, `Cargo.toml` and `Cargo.lock`.
They were hashed before the full checks and all 35 matched after validation.
The two additions are `src/capture.rs` and this report.
The read-only local check
`pwsh -NoProfile -File target/phase1.5-1799c012e7e3/verify.ps1`
verifies these inputs, the seven reviewed paths, the executable, both
test lists, the screenshots and the empty index. See `final/verification.log`.

Both profiles had zero failures, ignored, measured or filtered tests.
`coverage.ps1` compared the full names with the two Phase 1.4 logs and
checked all 114 original test bodies against the checkpoint with line
endings normalized. All 114 were unchanged. See `original-tests.txt`,
`final/coverage.log`, `final/original-test-bodies.sha256` and the two
`final/*-tests.txt` lists. The nine additions were as follows.

| New test | Main assertion |
| --- | --- |
| `capture::tests::default_off_never_sends_or_verifies_a_request` | A callback that would panic stays unused. |
| `capture::tests::saved_on_startup_rejection_is_visible` | The saved choice survives, both errors appear, repeated presentation queues nothing. |
| `capture::tests::success_without_readback_is_only_an_acknowledgement` | Acceptance and unknown state are explicit. |
| `capture::tests::readback_distinguishes_matches_monitor_only_and_unexpected_values` | Compare 17, 1, 0 and an unknown DWORD independently. |
| `capture::tests::failed_removal_keeps_the_preference_and_discards_stale_readback` | Show failed removal, including a conflicting read of zero, until an explicit successful change. |
| `capture::tests::unchecked_preference_can_request_removal_without_enabling_or_saving` | A failed enable or mismatched clear can be followed directly by Off. |
| `capture::tests::a_client_reset_keeps_window_evidence_but_destruction_drops_even_pending_requests` | Reset, invalidation, a fresh state and unavailable handle stay distinct. |
| `preferences::tests::capture_preference_round_trips_without_runtime_evidence` | Temporary legacy and shared files retain the explicit false value and an unknown field. |
| `windows_ops::capture_errors_are_sampled_on_failure_and_ignored_on_success` | Controlled thread error codes survive later changes. A success ignores a stale code. |

## Interactive Windows verification

The release runs used isolated child APPDATA. Each interactive case had
a fresh directory. The nine automation captures shared one isolated
directory. The interactive harness checked the process ID, window title
and ownership, bounded the
startup and shutdown waits, and sent Windows input only to the launched
fixture. Screenshots show the fixture client area. Local preference-error
images include temporary workspace paths. The evidence is excluded from Git.

### Settings with simulated responses

`pwsh -NoProfile -File target/phase1.5-1799c012e7e3/settings.ps1` exited 0.
The new standalone mode uses the ordinary window creation, ImGui warning,
checkbox, status, startup state and click processing. It omits the other
tabs and uses in-memory choices. It has no client discovery, workers,
game controls, startup renaming, font cache, preference load/save or
native affinity callback. All shown outcomes are simulated, including
errors 5 and 87. The independent native observation above is external to
the application's result display.

Each command below uses `target/release/f1t-rust.exe`. To repeat a case,
run the indicated arguments alone with a fresh child APPDATA, use the
listed controls in order and close the window. Each `settings-CASE/`
contains `actions.log`, `stdout.log`, `stderr.log` and the named PNGs.

| Arguments | Exit | Interaction and screenshots |
| --- | --- | --- |
| `--capture-state-test off` | 0 | No initial operation in `start.png`. Check and uncheck. `accepted.png` shows the exclusion setting and `cleared.png` shows no restriction. The log records 17 and 0. |
| `--capture-state-test rejected` | 0 | Saved On fails in `start.png`. Uncheck for `cleared.png`. Check again for `failed-enable.png`. Click Request removal for `removed-while-unchecked.png`. |
| `--capture-state-test unavailable` | 0 | Accepted On and Off without readback in `start.png` and `off-unverified.png`. Request removal submits one more Off. |
| `--capture-state-test removal` | 0 | From `start.png`, uncheck twice. `removal-failed.png` and `explicit-retry.png` both warn the previous setting may remain. The preference stays checked. |
| `--capture-state-test mismatch` | 0 | `start.png` distinguishes monitor only from the requested value. Uncheck for `cleared.png`. |

All 14 Settings frames were visually checked at 785 × 522. The harness
verified exact request sequences after idle input and after close. Four
simulated startup requests and ten clicks produced 14 calls in total.
No redraw added a request. Each 44-byte marker file and its timestamp
survived unchanged. Missing case, `typo` and `off --bot-test` after
`--capture-state-test` each exited 1 with usage feedback and no APPDATA
writes. See `invalid-run.log` and `guard/`.

### Earlier phase regressions

`pwsh -NoProfile -File target/phase1.5-1799c012e7e3/regress.ps1` exited 0.
All six child scripts exited 0 in `regression.log`. The harness reused
the [preferences](phase1.1-preferences-exit.md),
[patch](phase1.2-patch-metadata-recovery.md),
[automation](phase1.3-automation-error-recovery.md) and
[bot](phase1.4-bot-difficulty-validation.md) procedures. For a fresh run,
use new output directories to preserve previous captures. The preference
fixture requires a separate working directory for each case and an
absolute child APPDATA equal to its `fixture-appdata` subdirectory.

| Release arguments | Exit | Evidence and result |
| --- | --- | --- |
| `--preferences-test` | 0 × 3 | `preferences/` exercised repeated close, Cancel, edit, Escape, failed Retry and Exit without saving. Ten invalid bytes and mtime survived. `preferences-retry/` retained the original 40 bytes until explicit Retry saved `noAdmin=true` and `future.keep=true`. `writable/` closed 97 ms after resize, outwaited debounce while pending and after Cancel, then discarded while writable. The 37 bytes and mtime survived. |
| `--patch-test` | 0 × 2 | Automatic and manual retry each issued one simulated Counter request for 16.22. The manual click completed at 1,574 ms and the loading frame at 1,737 ms, before the first two-second retry. See `automatic/` and `timed/`. |
| `--capture-automation CASE target\phase1.5-1799c012e7e3\automation\CASE.ppm` | 0 × 9 | `ack`, `confirmed`, `reject`, `unknown`, `stale`, `instant`, `late`, `ban`, `chat`. Each used 16 samples and one current simulated write. The stale rejection was ignored. Expanded commands are in `automation/results.log`. |
| `--bot-test` | 0 | `bots/actions.log` and `bots/stdout.log` verify 36 clicks, one simulated POST for champion 22, MEDIUM, team 100, MIDDLE and empty UUID. Disabled controls, obsolete levels and a retired lobby produced zero extra POSTs. |
| `--capture-layout target\phase1.5-1799c012e7e3\layout\stats.ppm --no-font-cache` | 0 | The normal synthetic Stats view in `layout/stats.png` shows match history, champion statistics and players. P6 RGB, 765 × 560, max 255, 1,285,200 payload bytes. SHA-256 `7F81FBEA6FC4405ADB0324FD7EE14BEE078A99F8D67F1F75E043578603A670E1` matches Phase 1.4. |

All 50 final PNGs were inspected visually on Direct3D 11. The Stats image,
nine automation images, five patch frames and 13 bot frames matched Phase
1.4 byte for byte. See `final/screenshots.csv` and `final/screenshots.log`.

## Independent review and limits

This session used GPT-6.3 Astra at Max. The two independent read-only
reviewers used GPT-6.3 Astra at Extra High. One checked Win32 contracts,
error sampling, handle lifetime and reconciliation. The other checked
preference persistence, UI language, scope and regressions. Both identified
the same misleading color in the first preview. The generic formatter
interpreted “No request sent” as success because it contained “sent”.
The final control chooses neutral or warning text directly from the evidence.
Compare `preview-off/start.png` with `settings-off/start.png`.
Both reviewers rechecked the implementation, report, Settings images
and evidence and found no unresolved blockers. The report's final
acceptance text and file hash were updated after their review.

The tests do not exercise a live League client, native setter acceptance
or rejection, actual HWND recycling, older Windows releases, OpenGL or
capture effectiveness. No change was made to native graphics, automation,
bot behavior, LCU protections, Honor or postgame. No additional capture
exclusion technique, window or automatic reapplication was introduced.
Phase 1.5 is local, unstaged and uncommitted. No publication took place.
