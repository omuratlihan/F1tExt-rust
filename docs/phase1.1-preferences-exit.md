# Phase 1.1 · Safe exit after a preferences save failure

**COMPLETE on Windows, 17 December 2026.** The working tree on
`fix/f1text-preferences-exit` passed the automated checks, native recovery
scenarios and separate synthetic rendering check. The implementation and
this report are unstaged and uncommitted.

## Local checkpoint

The starting branch was `chore/f1text-phase0-baseline` at
`199da0e311e98fe193295783f24b15e0193e6207`. The index was empty of changes.
The six Rust edits and three documents matched the reviewed scope. All 30
source and build input hashes and the release executable matched the
[Phase 0.1 evidence](phase0.1-clippy-cleanup.md). The original
[Phase 0 results](phase0-baseline.md) still describe the reference commit.

Only those nine paths were staged. Their staged blobs matched the reviewed
contents and `git diff --cached --check` exited 0. One local commit,
`65270ad470ec784bcc295f3dc65a002771e03db5`, recorded the baseline. Its parent,
tree, file list and clean status were verified before creating the fix branch.
No remote operation was performed.

## Behavior and scope

Previously, every failed close save returned before the shutdown signal and
event-loop exit. A persistent read error could keep the window open indefinitely.

| Event | Result |
| --- | --- |
| Close, save succeeds | Synchronize the saved automation settings, save once and exit normally. |
| Close, save fails | Clear the previous debounce deadline. Keep workers running and show one modal with the actual error. |
| Close again while pending | Keep the same decision open without another save. |
| Retry save | Call the ordinary saver once. Refresh the error on failure or exit on success. |
| Cancel or Escape | Keep edits and the error visible in the application. Resume normal use with no stale deadline. A later edit or close can save. |
| Exit without saving | Skip the save and signal graceful shutdown. Earlier writes and client actions are unaffected. |

* `src/preferences.rs` adds the production `SaveState` and four tests. Only
  editing can schedule the 500 ms timer. A close attempt consumes the deadline
  before invoking the saver. The original `try_load`, `read_config`, `save`
  and `save_to` paths are unchanged. Invalid JSON, non-object roots and read
  errors still stop a write. Missing files still initialize normally. Valid
  saves merge unknown keys and use the existing temporary file and replacement.
  There is no automatic backup.
* `src/main.rs` routes close requests and modal choices through that state.
  Once exit is committed it signals the existing closing flag and calls
  `target.exit()`. Queued events cannot draw, reschedule a save or reopen the
  dialog. Channel teardown, worker joins and renderer ownership are unchanged.
  Smoke and capture modes still skip ordinary close persistence.
* `src/ui.rs` draws the modal in place of the tabs while pending. Tab-specific
  popup and disabled scopes cannot cover it. This also excludes immediate
  writes from controls and input deactivation. The capture-exclusion handler
  is gated separately. Cancel has default focus. Escape cancels. There is no
  discard shortcut. A generation change calls `View::reset_session`, which
  carries the preferences, decision and error into the new view.

## Automated checks

The same Windows 11 Pro x64 host used stable `x86_64-pc-windows-msvc`, rustc
and Cargo 1.100.1, rustfmt 1.11.0-stable, Clippy 0.1.100, vcpkg 2026-11-30
and FreeType 2.15.0 for `x64-windows-static`. The existing MSVC and SDK setup
and `+crt-static` were retained. The build shell prepended
`%USERPROFILE%\.cargo\bin` to PATH and set `VCPKG_ROOT` to
`%LOCALAPPDATA%\Tools\vcpkg` for the process.

All new evidence is local under ignored `target/phase1.1-c863b5a527b0/`.
Commands ran sequentially from the repository root. PowerShell recorded
`$LASTEXITCODE` immediately after each Cargo pipeline in `results.log`.
See also `tools.log` and `tested-sources.csv`.

| Command | Result | Exit | Evidence |
| --- | --- | --- | --- |
| `cargo fmt --all --check` | PASS | 0 | No formatting diff |
| `cargo clippy --all-targets --locked -- -D warnings` | PASS | 0 | `clippy.log` |
| `cargo test --locked` | PASS | 0 | `debug.log` |
| `cargo test --release --locked` | PASS | 0 | `release.log` |
| `cargo build --release --locked` | PASS | 0 | `build.log` |
| `git diff --check` | PASS | 0 | Tracked diff against the checkpoint. The new report was reviewed separately. |

| Profile | Original passed | Added passed | Executed | Failed | Ignored | Measured | Filtered out |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Debug | 79 | 4 | 83 | 0 | 0 | 0 | 0 |
| Release | 79 | 4 | 83 | 0 | 0 | 0 | 0 |

Both test-name sets include all 79 prior names. The added `preferences::tests`
use explicit temporary paths and the production save controller.

| Regression | Evidence |
| --- | --- |
| `first_close_saves_once_and_ignores_queued_events` | An absent file becomes readable with the edit. Another close and late timer cannot invoke the saver. |
| `cancel_after_session_refresh_keeps_edits_and_drops_stale_saves` | The real view reset retains pending state. Duplicate close, pending timer and Cancel do not save. Later editing and close work. |
| `discard_after_failed_retry_preserves_invalid_settings` | Malformed and array-root files match their original bytes after failed close, failed retry and discard. |
| `retry_updates_error_then_saves_after_temporary_file_is_unblocked` | A different retry error replaces the first. Removing an empty directory at the temporary file path allows the next save and preserves an unknown key. |

## Native recovery evidence

The tested executable was `target/release/f1t-rust.exe`, SHA-256
`F71742EA9A6107865DCB2C5841D87B63E86FEB8D0DBA2D5E5C10F8E0317A229E`.
Each run launched it with only `--preferences-test` from a fresh case directory.
The child alone received an absolute `APPDATA` pointing to that directory's
`fixture-appdata` subdirectory. The mode checks the directory before loading
preferences and rejects missing or mismatched paths and other arguments.
It starts no client, automation or Counter workers and exposes only a local
checkbox. It bypasses startup renaming, capture exclusion and the font cache.
The real window, save path, modal, close events and exit path are shared.

The local scripts `exercise5.ps1` and `verify-writable.ps1` targeted the launched
child's window with `WM_CLOSE`, mouse and keyboard messages. They checked
ownership, waited for the titled window, used bounded waits, captured the
client area and checked process exit and file contents. Initial harness
attempts failed to identify a drawable window during startup. Those children
were cleaned up and the attempts excluded. The three runs below exited
normally with code 0 and empty stderr. Each directory has `actions.log`,
`stdout.log`, `stderr.log` and the local screenshots.

* **Malformed JSON — `invalid5/`.** Close showed the actual invalid-file
  error and all three choices in a readable 785 × 522 Direct3D 11 frame.
  Repeated close kept one dialog. Cancel allowed editing the checkbox. A
  later close reopened recovery and Escape returned with the edit intact.
  Retry on the persistent error stayed open. Exit without saving then exited.
  See `dialog.png`, `cancel.png`, `escape.png` and `retry-failed.png`.
  The 10 original bytes and last-write time matched throughout and after
  exit. SHA-256 was
  `CBDF3B1F91AE32FE1EA292AC6CCCF19222F97929F531523F0D15D885052C00C4`.
* **Recoverable write error — `blocked5/`.** An empty directory named
  `config.rust-<child PID>.tmp` beside the valid fixture caused OS error 5.
  After removal, another close still left the original 40 bytes untouched.
  Explicit Retry saved the changed `noAdmin` value, kept `futureKey.keep = 1`
  and exited. See `obstructed.png` and `still-pending.png`.
* **Writable before discard — `writable/`.** Close was posted 108 ms after
  a resize, before the debounce deadline. After removing the obstruction,
  resizing again while pending and waiting beyond 500 ms caused no write.
  Enter did not discard or dismiss. Cancel retained the edit with no late
  save. The next close was obstructed again, then the path was made writable
  before explicitly discarding. The original 37 bytes and timestamp survived
  exit. SHA-256 was
  `23BC26F15239CC0FFDD837FFE7C2A5BD8F129FB312B5A4695CB43924940CF3DC`.
  See `after-enter.png`, `after-cancel.png` and `before-discard.png`.

A separate local ImGui probe used the extracted production dialog and theme
with an existing modal in a disabled scope. Retry was clickable and Escape
returned Cancel. Compilation and execution exited 0. See `popup.rs` and
`popup.log`. This check is outside the Cargo totals.

## Separate rendering check and limits

`.\target\release\f1t-rust.exe --capture-layout target\phase1.1-c863b5a527b0\layout\stats.ppm --no-font-cache`
exited 0 within the 45-second limit. Direct3D 11 produced P6, 765 × 560,
maximum 255 and 1,285,200 RGB bytes. Inspection of `layout/stats.png`
confirmed readable match history, champion statistics, player lists and
shared matches. The PPM hash matched Phase 0.1. This capture skips preference
persistence and contributes only rendering evidence.

No real account, client action, live session switch or OpenGL run was used.
Session replacement is covered by the production reset regression. Screenshots
and logs stay local. No dependencies, build settings or separate backup
systems changed. The [roadmap](rust-migration-roadmap.md#1-stabilize-verified-behavior)
keeps patch loading and the other reliability work separate.
