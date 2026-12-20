# Phase 1.2 · Player identity and patch recovery

## Starting point and confirmed defect

The local Phase 1.1 checkpoint is `d75b103ff5635e3e1673c007765eb0fc53ae9fef`,
parent `65270ad470ec784bcc295f3dc65a002771e03db5`. It contains only
`src/main.rs`, `src/preferences.rs`, `src/ui.rs`, the
[Phase 1.1 report](phase1.1-preferences-exit.md) and the
[roadmap](rust-migration-roadmap.md). The 30 tested inputs and the executable
matched the prior local evidence. The fix branch started clean at the checkpoint.

Source references below are to that checkpoint. The original transition was
connected → player assigned → optional patch GET → no further identity work.

* `src/stats.rs:614–620` assigned the current summoner before a fallible
  game-version GET. It silently discarded request errors and accepted an
  unchecked two-component prefix on success.
* `src/main.rs:473–504` reset the worker on connection change and retried
  identification only while the name was empty. Returning a patch error alone
  would leave that guard closed after a successful identity read.
* `src/counter.rs:74–111` required two numeric components. The Retry action
  in `src/ui.rs:700–735` reset matchup and champion availability work
  without fetching the missing prerequisite.
* Data Dragon in `src/main.rs:80–102,936–941,968–979` only expanded an
  existing prefix for display. Its reply checked the prefix alone and the
  cached display could outlive the session.
* `src/lcu.rs:202–267` tracks changes to the local connection and checks
  generation before sending. A blocking GET can still span a client change.

## Corrected lifecycle

| Event | Identity and patch | Counter |
| --- | --- | --- |
| Connect | Publish the identity result independently. Schedule a patch read for the connected generation even if the name is still empty. | Show waiting or loading until there is a valid prefix. |
| Patch read, scheduling or delivery fails | Keep the player and statistics. Record the error and the next deadline if any. | Show patch failure, error details on hover and **Retry patch**. Hold both provider and availability work. |
| Deadline or manual retry | Queue one patch read. A click during a failure starts a fresh bounded series. | Keep the selection. Repeated frames cannot start parallel attempts. |
| Valid response | Store the major.minor prefix. A later first identity in the same session keeps the patch. | Request the selected matchup once. Show provider loading, availability, suggestions or a separate provider error with its own Retry. |
| Disconnect, new generation, selected client change or replacement of a known player | Drop pending replies, deadlines, prefix and display version. | Invalidate selection, pending requests, results and errors. Leaving draft or changing games also clears the matchup. |

### Implementation and scheduling

* `src/stats.rs` keeps `Service::identify` focused on the summoner. Model
  snapshots no longer carry patch data. The existing three-second identity
  retry while the name is empty remains separate. The pickability job now
  carries the originating UI session.
* `src/patch.rs` owns the version parser, query and `State` transitions.
  `Waiting` becomes `Loading` on successful enqueue. A reply becomes
  `Ready` or `Failed`. Queue full, worker unavailable and a dropped reply
  sender also produce a visible failure. Only failures can be manually retried.
* `src/main.rs` drives this state in `AboutToWait`. A single-slot channel
  feeds the existing serial LCU worker via nonblocking sends. The UI checks
  the attempt's local reply channel every 250 ms while loading. It uses the
  earliest applicable monotonic deadline alongside preference and report
  timers. Network calls and retry sleeps never run on the UI thread.
* `src/ui.rs` keeps patch state on the view, renders the status and retry
  controls, gates both Counter jobs and checks completions. The new
  `--patch-test` path uses the same header, controls and result handling.
* `src/counter.rs` validates the version again when creating a request.
  Matching still uses the first two numeric components. Their spelling is
  preserved, both must fit `u16` and the major must be nonzero. Additional
  numeric build components may be longer. Empty, signed, nonnumeric or
  incomplete components are rejected, including malformed suffixes that
  the old truncation ignored. No fallback version is guessed.

One initial attempt and up to three automatic retries cover short outages.
Delays of 2, 4 and 8 seconds start when failure is observed, spacing out
repeated errors and stopping background work after four failures. The same
limit covers invalid replies. Manual recovery remains available afterward.
These are earliest scheduling times. The worker may still be handling a
regular job, refreshing draft data or waiting up to a second on its regular
job queue. No additional network thread or per-frame GET is required.

### Session boundaries and review

The worker checks the connected generation and observed player before a
patch read and refreshes the connection after blocking identity and patch
reads. It skips stale queued jobs and checks for shutdown before more work.
Each patch attempt has a dedicated reply channel. A reset drops its receiver,
so delayed successes and failures cannot address the new attempt. This
rejects obsolete results without promising cancellation of an active GET.

The view advances its session number when context changes. A known PUUID
change counts as replacement, with a previously known name as fallback
when the old PUUID is absent. Learning the first identity is allowed.
Session detection still depends on changes observed by the existing client
and identity paths. There is no new continuous account poll.

Provider results require the same UI session, connected generation, draft
phase, game, patch and exact pending request. Pickability replies check
session, generation, draft and game. Public matchup caching still uses
champion, role and patch, rebinding a hit to the current request. Provider
response checks remain in place. Optional Data Dragon display updates also
require the same session and prefix and cannot supply a missing LCU patch.

Two independent read-only reviews covered the change.

* The session reviewer called out first identity arrival, stale queued
  completions, changes during blocking reads, same-prefix reconnects and
  shutdown. The guards and invalidation above address these cases. A
  repeated selection of the current process leaves its session intact.
* The Counter reviewer called out premature availability work, retry routing,
  the width of the failure message, parser compatibility and a possible
  false-positive fixture exit. The shorter status and button were checked
  visually. The fixture requires acceptance of a recovered result before
  reporting success. Numeric build suffixes retain the existing prefix
  normalization. A nonnumeric suffix or zero major would now need evidence
  of a valid provider mapping before being accepted.

No blocking review item remained. LCU loopback HTTPS, credential handling,
TLS policy, disabled proxy and redirects, route checks and timeouts are
unchanged. The fixture accepts no endpoint override. No dependency, lockfile,
build, native graphics, preference storage or automation change was needed.

## Regression evidence

Seven new tests use explicit times, in-process channels and queued LCU mocks.
The test names below omit the module and `tests` prefixes.

| Test | Observed contract |
| --- | --- |
| `patch_and_identity_can_finish_in_either_order` | Normal success and an initial identity error followed by a valid patch read and identity recovery. |
| `counter_recovers_after_patch_timeout_without_reloading_player_or_statistics` | One identity GET, patch timeout, no premature Counter work, successful patch retry, preserved player and rank, one normalized matchup request and accepted result. |
| `backoff_is_bounded_and_manual_retry_rearms_only_a_failure` | No duplicates across repeated polls or clicks, exact delay boundaries, exhaustion, then manual success. |
| `busy_queue_lost_reply_and_closed_worker_are_retryable_failures` | Full queue, abandoned reply and disconnected worker leave no permanent loading state. |
| `unusable_versions_never_become_ready_or_form_a_provider_request` | Non-string replies and malformed versions fail before use. |
| `obsolete_replies_and_deadlines_cannot_cross_session_boundaries` | Switch players, disconnect and reconnect. Deliver old success and failure after the new session has 16.23. Both are discarded. Disconnect also removes a scheduled retry. |
| `same_patch_and_matchup_cannot_accept_another_players_late_results` | With an identical request key, obsolete display and provider results cannot change the next player's state. |

The stale-response evidence uses controlled reply ordering in tests.
The Windows interaction below separately exercises the visible recovery flow.

## Windows validation

The tested working tree is based on the Phase 1.1 checkpoint on
`fix/f1text-patch-recovery`. Windows 11 Pro x64 used Rust and Cargo 1.100.1,
Clippy 0.1.100, rustfmt 1.11.0-stable, `x86_64-pc-windows-msvc`,
`+crt-static`, vcpkg 2026-11-30 and FreeType 2.15.0 for
`x64-windows-static`. The existing MSVC and SDK environment was reused.
The earlier inventory recorded 19.52.37029 and 10.0.26100.0 respectively.

Evidence is local under ignored `target/phase1.2-cd2895d292b3/`.
`tools.log`, `results.log` and `tested-sources.csv` identify the environment,
native exit codes and 31 source/build input hashes. Local workspace prefixes
were shortened for privacy. The release binary `target/release/f1t-rust.exe`
has SHA-256 `9022971E52C0AE4B98DC97C79520C2A1E74984A0EB4A0118304D84EE3E942A8F`.

| Command | Result | Evidence |
| --- | --- | --- |
| `cargo fmt --all --check` | PASS 0 | `results.log` |
| `cargo clippy --all-targets --locked -- -D warnings` | PASS 0 | Zero findings in `clippy.log` |
| `cargo test --locked` | PASS 0 | `debug.log`, 90/90 |
| `cargo test --release --locked` | PASS 0 | `release.log`, 90/90 |
| `cargo build --release --locked` | PASS 0 | `build.log` |
| `git diff --check` | PASS 0 | Tracked edits. Both new files also checked separately. |

Both profiles retained all 83 passing Phase 1.1 test names and added the
same seven passing tests. Each reported zero failed, ignored, measured or
filtered out. The four Phase 1.1 preference regressions remain intact.

### Offline Direct3D 11 checks

All commands used the release executable above, a disposable child
`APPDATA` directory and bounded process waits. The interaction scripts
targeted the launched window by PID. No normal application startup was used.

| Arguments | Result | Local evidence and observation |
| --- | --- | --- |
| `--patch-test` | PASS 0 | `automatic/` shows failure, automatic loading without a click, then three suggestions. |
| `--patch-test` | PASS 0 twice | `manual/` shows the click sequence. `timed/` confirms the button took effect before automatic retry was possible. |
| `--capture-layout target\phase1.2-cd2895d292b3\layout\stats.ppm --no-font-cache` | PASS 0 | `layout/result.log`, `stats.ppm` and inspected `stats.png` under `layout/`. P6 RGB, 765 × 560, maximum 255, 1,285,200 payload bytes. The file hash matches Phase 1.1. History, champion statistics and player lists remained readable. |
| `--preferences-test` | PASS 0 twice | `preferences/actions.log` and `preferences-retry/actions.log` cover invalid bytes and a removable temporary-file obstruction. |

The patch test seeds a synthetic player, selected opponent, role and
pickable champions in a compact draft view. It uses no live workers,
preference persistence or provider HTTP. The first query receives a simulated
timeout. Wait for automatic retry or click **Retry patch**. Press Enter
during loading to release the synthetic `16.22.1` response. The real
request builder then asks for `16.22` once, and a fixture supplies the
results through the normal completion guard. Close the window after results.

The inspected 785 × 522 frames in `automatic/` and `manual/` show
`Example#TEST` throughout. `failure.png` shows the short error and button,
`retry.png` shows loading, and `ready.png` shows patch 16.22 and Caitlyn,
Sivir and Tristana against Ashe. The first manual run approached the
automatic deadline. In `timed/actions.log` the mouse release occurred
1,659 ms after process start and the loading frame was complete at 1,891 ms,
before even the earliest two-second deadline. Both timed frames were also
inspected. Each run's `stdout.log` recorded exactly one Counter request.
Identity retrieval itself was exercised by the mocked GET tests.

For preferences, Cancel, another close, failed Retry and Exit without saving
preserved all ten malformed bytes and the modification time. SHA-256 stayed
`CBDF3B1F91AE32FE1EA292AC6CCCF19222F97929F531523F0D15D885052C00C4`.
In the second run a repeated close left the original untouched. Explicit
Retry after obstruction removal saved the edit and retained the unknown
`future.keep` field.

## Verdict

**COMPLETE** for the local Phase 1.2 acceptance criteria. The five Rust files,
this report and the [roadmap](rust-migration-roadmap.md) are unstaged for
review. The recorded results cover the tested working tree. Live League
interoperability, public provider responses and OpenGL were not exercised.
