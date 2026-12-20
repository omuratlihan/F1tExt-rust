# Phase 1.3 · Automation outcomes and session ownership

## Baseline investigation

The local Phase 1.2 checkpoint `d1801aea5c88c290bfec6a8c01e264c3c970ecce`
has parent `d75b103ff5635e3e1673c007765eb0fc53ae9fef`. Its seven files matched
the reviewed patch recovery changes. All 31 source and build input hashes,
the release binary and the recorded 90 passing test names in both profiles
were checked before the commit. The implementation branch is
`fix/f1text-automation-feedback`.

At this checkpoint the Game controls in `src/ui.rs:425–503,531–632` update
the runtime settings. `src/main.rs:986–994,1147–1161,1181–1190` passes them
to a serial worker and saves a separate preference copy. The worker has its
own LCU generation counter. It polls at 250 ms while enabled. Settings could
reset its binding and acceptance timer in three different places. Changes
arriving during a slow read or an earlier write could miss the last check.
The UI dropped settings-channel errors and late results only checked that
some client was connected before storing a single status.

### Original operation inventory

Here `S` denotes `/lol-champ-select/v1/session`. All draft actions use the
current League client and session. Only participant discovery uses the
separate Riot client. Line numbers refer to the checkpoint.

| Operation and trigger | Identity, request and intended effect | Original failure, repetition and observation |
| --- | --- | --- |
| Auto accept after the configured delay | ReadyCheck with pending local response, POST `/lol-matchmaking/v1/ready-check/accept` | `ready.rs:157–197` treated failed reads as nonpending and discarded the POST result. Another pending sample could repeat the POST. GET `/lol-matchmaking/v1/ready-check` exposes the local response. |
| Immediate or timed pick and ban | Local active incomplete action, draft, action ID and kind, PATCH `S/actions/{id}` with the selected champion and completion flag | `champ_select.rs:464–489,713–770` propagated immediate errors into a discarded tick result. Late success claimed a completed effect from a request acknowledgement. A shared 600 ms timer allowed replay. The session can show the completed action and champion. |
| Position and pick-order replies | Received slot, kind and ID after delay, POST `S/{position-swaps or pick-order-swaps}/{id}/{accept or decline}` | `champ_select.rs:772–807` marked only successes, so a failure could retry, abort the tick and starve later work. Slot disappearance alone cannot prove the requested effect. |
| Bench choice | Explicit game, champion and start time, POST `S/bench/swap/{champion}` when available | `champ_select.rs:516–547` ignored some failures and could repeat the POST for ten seconds. The local team slot can show ownership. |
| Side notice and automatic chat | GET `/chat/v5/participants` to discover the draft conversation. POST `/lol-chat/v1/conversations/{cid}/messages` for the side or each configured message ordinal | `champ_select.rs:604–694` silently expired discovery, marked side notification before dispatch and counted a chat slot only after success. A lost reply could resend that slot. No delivery receipt was checked. |

`ready.rs:211–245` discarded the draft result and reset history when options
were disabled. `champ_select.rs:705–711` also reset it on missing or newly
populated game IDs. `lcu.rs:249–323` used a single string error path for
preflight failures, HTTP errors, transport loss and unreadable success
bodies. None of these establishes that a write can safely be repeated.

Optional field defaults in panel rendering, name resolution, unrelated
invite refresh, manual actions and best-effort event delivery after window
teardown have different responsibilities. Honor and postgame rules are
outside this fix.

## Implementation and outcome semantics

### Request boundary

`src/lcu.rs` shares the original authenticated request construction between
the regular JSON client and a status-only automation write path. The latter
checks cancellation immediately before sending. The regular JSON API still
returns its previous results. Loopback HTTPS, local authentication, route
restrictions, certificate policy, disabled proxies and redirects and the
existing 750 ms connect and 2.5 s request timeouts are unchanged.

`src/automation.rs` defines the outcomes, one-turn dispatch guard, live
adapter, feedback snapshots, publisher and UI receiver.

| Evidence | Display or action |
| --- | --- |
| Configured, no eligible action | Keep the setting enabled. Do not imply an attempt. |
| Pending reaction timer or room discovery | Waiting. A superseding configuration can invalidate the remaining work. |
| Invalid precondition or request preparation failure | Not sent, with a short local reason. A cancelled pending turn consumes no write. |
| Synchronous write in progress | The single worker owns the call until it returns. No success indication is emitted at enqueue time. |
| HTTP 2xx | Request acknowledged. These writes do not rely on a JSON response body. |
| HTTP 401 or 403 | Access rejected, with the status code. No automatic repeat follows a refusal. |
| Other non-2xx, including 409 and 5xx | Outcome unknown, with the HTTP code. No assumption that the server made no change. |
| Timeout or other send/response transport failure | Outcome unknown. A simulated effect followed by a lost reply exercises this branch. |
| Matching authoritative observation | Confirmed by client. This describes the observed state without attributing causality. |
| Missing, malformed or failed observation | Pause the affected decision. A read failure cannot establish that a prior operation failed or that a new action began. |

No idempotency contract is assumed. The worker does not automatically
replay any dispatched write. The HTTP acknowledgement and later client
observations are separate evidence. Error text contains controlled reasons
and numeric HTTP status codes. It excludes credentials, raw bodies, private
names, chat content and conversation identifiers.

### Scheduling, ownership and reconciliation

* `src/ready.rs` retains the 250 ms active polling loop, blocking idle
  wait and existing reaction delay. A timing gate becoming due authorizes
  evaluation only. Each pending check has at most one POST. Repeated
  `None` values and missing reads cannot rearm it. A later `Accepted`
  observation can confirm it. An observed answer followed by another
  pending check or an observed transition to another recognized phase
  admits a new check. The existing gate timing tests still pass.
* `src/champ_select.rs` keys automatic picks and bans by draft, local
  cell, kind and action ID. It preserves client hover priority, box fallback
  and late-mode precedence. Late actions require a finite countdown. An
  active local action and a later completed action with the same ID, kind,
  actor and champion support confirmation. An unrelated completion does
  not. A random candidate lookup has at most three reads at least 600 ms
  apart. The next session observation must still permit the action.
* Swap processing keeps separate delay and receipt records by kind and
  slot ID, including the original reply verb. A malformed slot cannot
  prevent processing a later valid slot. Disabling or retargeting resets
  unsent timers. A returned slot cannot cause an ambiguous reply to repeat.
  Bench attempts retain the explicit choice and ten-second availability
  window, then stop at the first write receipt. A known local cell is
  required to claim ownership.
* A draft turn allows at most one write or blocking preflight. Another
  action requires a fresh snapshot. Pick, ban and swap work retains a
  600 ms minimum interval across turns. Separate operations keep their own
  outcomes. No retry loop depends on the render rate.
* Chat requires one distinct champion-select conversation. Discovery runs
  at most once per 750 ms for ten seconds. The message deadline is separate
  from discovery. The configured 0–10 s delay, 1–10 message count and
  250–4,000 ms interval bounds remain. The side notice and each configured
  ordinal have independent receipts. A lost response consumes that ordinal.
  A later explicitly configured ordinal remains eligible even when the text
  is identical. Edits and toggles do not clear the receipt history. Old
  room IDs are excluded from new draft discovery using a bounded list of
  eight, and multiple distinct candidate rooms fail closed.
* An initial missing or zero game ID can become known without rearming an
  action. Once a positive ID is known, missing ID or local cell information
  suspends writes. A phase interruption clears pending draft timers while
  preserving dispatch guards. A different known game starts a fresh draft.

### Worker and UI boundaries

`src/stats.rs` carries a weak handle to the stats client's session.
`src/main.rs` assigns it when the connection changes and submits runtime
settings only to the live worker. The automation worker checks its own
local generation and matches the actual client session through the weak
handle. Independent worker generation counters need not agree. The handle
does not copy credentials or keep an obsolete session alive.

A monotonically increasing settings revision invalidates old work before
the new settings enter the queue. The worker checks revision, binding and
shutdown around blocking reads, checks again before sending, and validates
the connection before publishing. There is no queue of outstanding mutations.
`Settings::apply` accounts for both the UI session and generation and
identifies a newly resolved player even within the same generation. Missing
identity preserves the last known owner. A returning player keeps dispatch
guards without inheriting old results. A different player starts fresh.
A local invalidation cannot cancel a request already on the wire or undo
an external effect.

`src/ui.rs` renders bounded, nonmodal lines in the Game tab. The worker
publishes the current receipt in the write turn and replaces it when the
observation changes. Equal snapshots in the same revision are suppressed.
The UI rejects outdated revisions and out-of-order sequence numbers. It
checks ready or draft phase, game and applicable local action before display,
so the independently refreshed panel can catch up. At most 24 lines are
kept per snapshot. Old status leaves the display on supersession, reset or
phase change. Closed settings channels and worker termination show an
unavailable status. Routine failures do not modify saved settings.

## Independent review

Both read-only reviewers inspected the changes and rechecked the corrections.

| Finding | Resolution |
| --- | --- |
| Identity may resolve after the first session update. Local generation numbers are independent. | Check the weak connection binding and evaluate the latest nonempty owner on every settings update. A regression covers a delayed returning owner and a delayed different owner. |
| Delayed publication could hide a write result if the slot disappeared immediately. | Publish the receipt in the current turn. Reconcile later and retain stable draft action IDs for deduplication. |
| A phase interruption, partial game data or ordinary edit could rearm an uncertain operation. | Preserve attempt records across these transitions, gate missing context, and recheck before mutations. Reset pending timers separately. |
| Cached chat destinations, ambiguous rooms and duplicate delay on re-enable | Exclude retired rooms, require a unique destination and separate discovery from the send deadline. The maximum-delay regression uses the production configuration path. |
| Stale bench messages, malformed slot starvation and changing swap intent | Filter by current choice and game, require a real cell, skip only the malformed slot and store the original verb. |
| Three original draft tests were accidentally displaced during test adaptation. | Restored their original bodies from the checkpoint. The final test-name comparison checks all 90 original names in each profile. |

The suggestion to stop the entire chat sequence after a lost reply was
narrowed to the affected ordinal. The configured count expresses distinct
operations. The two-ordinal test requires exactly two writes, including the
one with the lost response. Neither reviewer reported an outstanding blocker
after the final identity fix.

## Regression results

The test harness preserved all 90 original test names and added 14.
Two existing draft assertions were deliberately updated.

* `automated_pick_prefers_client_hover_and_late_feedback_reports_the_source`
  still checks the exact method, action URL, champion, completion body,
  game and hover source. Both modes now require acknowledgement text.
  The old assertion claimed a completed pick before an observation.
* `bench_retry_rejects_a_new_champion_select` still checks the exact POST
  and cancellation on a changed game. Its first HTTP 409 used to leave the
  write eligible for replay. It now requires an explicit unknown outcome
  and exactly one request.

| New coverage | Evidence |
| --- | --- |
| Pending accept and missing samples | Waiting, simulated execution with lost reply, ten further pending observations without another POST, confirmation, new rejection and new acknowledgement. |
| Immediate and late pick and ban | All four combinations report a refusal on the first write. Repeated samples are deduplicated. Another action can run. A different champion cannot confirm the requested effect. |
| Lost chat reply | Side and normal chat have distinct outcomes. Two configured slots produce two chat writes, including one lost reply. Edits and transient game IDs do not rearm the first. |
| Independent swaps | Position and order receipts with the same numeric ID remain separate through temporary disappearance. |
| Swap configuration | A new delay starts after re-enable. A malformed first slot does not starve a valid second slot. A verb change cannot replay an attempted reply. |
| Room ownership | Incomplete game snapshots, multiple rooms and retired conversations cannot direct messages to a stale room. A fresh destination works. |
| Anonymous draft and reconnect | An unresolved pick survives a phase interruption, assignment of the game ID and reconnect. Another known game can run. |
| Chat configuration | After disable and re-enable, discovery runs independently and a configured ten-second delay applies once. |
| Bounded preflights | Three random candidate reads, no write for an inactive action and 14 unsuccessful discovery reads within the ten-second window. |
| Snapshot order | Both delayed success and failure from an old revision and an older same-revision sequence are ignored. |
| Worker binding | Different generation counters can own the same live connection. Equal counters cannot validate another client or a dropped owner. |
| Worker controls | Disable and shutdown invalidate old revisions. Failed settings delivery marks the worker unavailable. The exit guard signals termination. |
| Reconnecting ready check | An unresolved acceptance is guarded after reconnect. An observed answer admits a new check. |
| Delayed identity | Empty identity followed by the same player retains the guard. A different player identified in the same generation receives a fresh lifecycle. |

## Final Windows validation

Windows 11 Pro x64 reused the installed MSVC environment and static CRT.
The final tool log records `x86_64-pc-windows-msvc`, Rust and Cargo 1.100.1,
Clippy 0.1.100, rustfmt 1.11.0-stable, vcpkg 2026-11-30 and FreeType 2.15.0
for `x64-windows-static`. MSVC 19.52.37029 and SDK 10.0.26100.0 are from
the prior inventory. No installer or dependency change was needed.

Evidence remains local under ignored `target/phase1.3-013553b27af6/`.
The accepted build logs are under **`final/`**. Earlier runs are retained
separately. The initial Clippy check exited 101 for
`clippy::double_ended_iterator_last`. The final lookup searches backward.
The 95-test intermediate result lacked three old cases. The 100- and
103-test runs preceded further guards and the last identity regression.
Only the final 104-test run covers the delivered sources.

| Command | Result | Local evidence |
| --- | --- | --- |
| `cargo fmt --all --check` | PASS 0 | `final/results.log` |
| `cargo clippy --all-targets --locked -- -D warnings` | PASS 0 | `final/clippy.log`, zero findings |
| `cargo test --locked` | PASS 0 | `final/debug.log`, 104 passed |
| `cargo test --release --locked` | PASS 0 | `final/release.log`, 104 passed |
| `cargo build --release --locked` | PASS 0 | `final/build.log` |
| `git diff --check` | PASS 0 | Tracked edits, plus separate checks of all new files |

Each test profile reported zero failed, ignored, measured or filtered out.
The 33 inputs in `final/tested-sources.csv` matched the final source and
build files. The release executable `target/release/f1t-rust.exe` has
SHA-256 `310BBD71531AA5121B8518A073744D6A1F887D750526819DEEA224041F5C515E`.

### Direct3D 11 and interaction evidence

All processes used the same release executable, isolated child APPDATA
directories and bounded waits. Captures used the existing Windows renderer.
Each P6 image had a 765 × 560 RGB payload of 1,285,200 bytes and maximum
value 255. The PNG previews were visually inspected.

The fixed `src/automation_fixture.rs` scenarios can be run from the
repository root with the following PowerShell command pattern, using a
fresh ignored destination directory and a disposable child environment.

```powershell
$dir = "target\phase1.3-$([guid]::NewGuid().ToString('N'))"
$isolated = (New-Item -ItemType Directory -Path "$dir\isolated").FullName
foreach ($case in 'ack','confirmed','reject','unknown','stale','instant','late','ban','chat') {
    $child = Start-Process -FilePath '.\target\release\f1t-rust.exe' -WindowStyle Hidden -PassThru `
        -ArgumentList '--capture-automation',$case,"$dir\$case.ppm" -Environment @{APPDATA=$isolated}
    if (!$child.WaitForExit(30000)) {
        $child.Kill()
        throw "Capture timed out for $case"
    }
    if ($child.ExitCode) { throw "$case failed with exit $($child.ExitCode)" }
}
```

The harness used `Start-Process` with redirected output, a per-child
environment and a 30-second timeout for each automation capture.
`automation/results.log` contains the expanded commands and return codes.
Every case exited 0. Each current operation received 16 simulated samples
and dispatched exactly one write.

| Captures in `automation/` | Observed result |
| --- | --- |
| `ack.png`, `confirmed.png` | A neutral request acknowledgement and a separate green confirmation after an Accepted observation. |
| `reject.png`, `unknown.png` | Red access rejection with HTTP 403 and amber unknown outcome on timeout. The latter simulated one server effect before the lost reply. Each case published one distinct snapshot. |
| `stale.png` | A previous session's delayed rejection was delivered after the new acknowledgement. The monitor ignored it and the current acknowledgement remained visible. |
| `instant.png`, `late.png`, `ban.png` | Consistent readable refusal text including champion and hover source. The late scheduler received a synthetic two-second sample. The preview panel has no live countdown. |
| `chat.png` | An unknown first message after one simulated effect. Discovery and outcome produced two distinct snapshots. No repeated send. |

These are rendered Game-tab statuses produced through the real acceptance
gate, draft scheduler, receipt handling, publisher and monitor. The input
models, clock, endpoint outcomes and player are synthetic. No worker
connection, live authentication, HTTP transport or real side effect was
exercised. The scenario driver runs before rendering. This is a visual
integration check, with no interactive automation retry control added.
Existing sample lobby and Honor text is unrelated fixture data.

| Other release arguments | Result and local evidence |
| --- | --- |
| `--capture-layout target\phase1.3-013553b27af6\layout\stats.ppm --no-font-cache` | PASS 0. `layout/result.log` and `layout/stats.png`. History, champion statistics and player lists remained readable. The PPM hash matches Phase 1.2. |
| `--patch-test` | PASS 0 twice. `automatic/` and `timed/` cover automatic and manual recovery. A Windows mouse click finished at 1,560 ms and loading was captured at 1,721 ms, before automatic retry. Enter released the response. Both runs produced one 16.22 Counter request and the expected recommendations. All five frames matched the corresponding Phase 1.2 captures. |
| `--preferences-test` | PASS 0 twice. `preferences/actions.log` records Cancel, another close, failed Retry and explicit discard. The ten malformed bytes and modification time were unchanged. `preferences-retry/actions.log` confirms the edit and unknown field persisted on explicit retry after obstruction removal. |

The patch and preferences checks sent Windows messages only to verified
child windows. The malformed preference fixture retained SHA-256
`CBDF3B1F91AE32FE1EA292AC6CCCF19222F97929F531523F0D15D885052C00C4`.

## Limits and verdict

* No reliable unique ready-check ID is used by this source. If every
  intervening phase and answer is missed, two identical pending samples
  cannot safely distinguish a new check. The conservative choice is to
  withhold another automatic POST. Similarly, indistinguishable anonymous
  draft actions retain the guard until stronger context becomes available.
* Guards are in memory and apply to operations observed by this worker.
  They cannot provide exactly-once guarantees across restarts, other
  programs or manual actions. No live protocol, external service or OpenGL
  verification was performed.
* Work stays on the existing serial worker. An outstanding request or a
  fresh observation can delay the next operation. No throughput or CPU
  improvement was measured. There are no GUI network waits, new threads
  for automation, new dependencies or changes to native graphics.
* Historical reports, preference persistence, patch recovery, Counter,
  Honor and postgame implementations remain intact.

**COMPLETE** for the stated local Windows and offline criteria. Phase 1.3
is unstaged and uncommitted on `fix/f1text-automation-feedback`. The only
new commit is the Phase 1.2 checkpoint. See the
[roadmap](rust-migration-roadmap.md) for the next scoped task.
