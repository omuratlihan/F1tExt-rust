# Phase 3B · Stats history and selected match

December 20, 2026 · [Roadmap](rust-migration-roadmap.md) · [Local verification](local-verification.md)

**Local Windows Core and Desktop passed** on the same executable.
This is offline qualification of the existing ImGui screen.

## Source and scope

The fetched `origin/main` was PR #2 merge
`e56c0d23829633e23895e1f68271a95ce1d37f29`, tree
`4f54e11308f4805c4913345977c27ad6f2b86ea9`. Its second parent
`cfe2e918866ea5a8f493b170bc0f45e4c19285dd` on
`integrate/f1text-verified-core` was the clean initial checkout with the
same tree. The new `refactor/f1text-stats-presentation` branch starts at
the merge. The separate clean `ci/f1text-core-registration` worktree
remained at `348027ffb2144164fff3c6267fc43b549ef32934`. Local main, older
feature branches and recovery refs were left in place.

The final application source is commit
`bec5f7109f103aa8a0459fe491787dd3120af37b`, tree
`11c7dae3ca5158d2d636a7d7ae1afd52ca8e99c0`, directly on that merge.
All 70 tested inputs matched the index and committed blobs. One matched
directly and 69 used reversible CRLF conversion. Both commit identities
matched the repository's verified GitHub noreply identity. The following
commit changes only these three reports. Its own SHA and tree are recorded
in the publication handoff and can be read from this file's history.

```powershell
git log -1 --format="%H %T" -- docs/phase3b-stats-history-presentation.md
```

## Data flow

Before this slice the [serial worker](phase3-shared-core-stats-worker.md)
published a cloned model and a generic foreground status. ImGui used a
nonempty vector to decide whether to draw history and inferred selection
from the most recent successful detail. A row click already requested a
game ID. There was no independent pending selection or same-session read
receipt. The worker remains the only owner of the client and service.

```text
Lcu.refresh -> generation / connectivity -> Service.reset + weak binding
             -> current summoner -> Session -> projected Model (player)
ImGui click -> Requests.submit -> State.submit -> one nonblocking queue slot
             -> Inbox.run -> Service.run(History | Detail(id)) -> refresh
             -> MatchRead(request, model, status) -> Event.project
             -> State.finish -> accepted Model and foreground notice
State.snapshot(&model) -> borrowed rows, selected ID, match number and players
                       -> ImGui tables, tooltips, sorting and clipboard
```

`src/stats/presentation.rs` has no renderer or window types. The frontend
stores one `State` alongside its other session state. The service model
supplies the data, the state owns selection and progress, and the existing
foreground message carries the diagnostic. Reading a snapshot cannot start
work. Only an explicit click or the existing smoke sequence submits a read.
The application still disables foreground controls while busy.

| Input | Transition and visible effect |
| --- | --- |
| No connection or missing player key | No context. Hide match data and disable the load button. A name alone previously stopped identity recovery. The existing three-second retry also covers a missing PUUID. Smoke waits before consuming History. |
| Identified player | Unrequested. No automatic history query. |
| Admitted History | Loading. The old snapshot stays visible and disabled while the request runs. A successful empty list now uses the existing game count with zero wins and losses, so completion is distinguishable from no request. |
| Completed History | Ready, empty or failed. As before, a dispatched refresh clears selection, detail, shared matches and the per-game cache, even on failure or if an ID remains. Click the same button to retry. |
| Admitted Detail | Loading for the clicked ID. Hide the previous game's rows when changing selection. On success show the current history row number, participants and ranks. Missing or empty participants are a failure. Keep history usable and retry by clicking the row. |
| Admission failure or lost worker | The match request fails visibly instead of silently losing the click or leaving a pending read. A rejected refresh has not run and retains the prior data. A newly admitted read clears the preceding message while loading. |
| Session change or stale completion | Clear obsolete ownership on a session change. An obsolete receipt changes neither data, status nor the loading label. A post-read disconnect can end its own request with a reset. |

History uses the current summoner endpoint, indices 0–19, with the first
20 entries in response order before filtering. There is no pagination or
additional account filter. Incomplete rows are skipped. Zero IDs, duplicate
IDs after the first usable row and non-object participants cannot establish
a new selectable row. A nonempty response with no usable rows fails. This
avoids collisions and false empty success. Champion grouping stays separate.
The detail service rejects non-object rows and a contradictory explicit
game ID before caching, including shared lookups. An omitted ID remains
compatible with the existing response shape. It still sorts by team, retries
missing ranks on explicit reread, and uses the game queue for Solo or Flex.
Per-player rank entries survive history refresh. Changing the observed
PUUID clears both game and rank caches, as does a service reset.

The queued request records generation, player and optional game. An
`Arc` identifies one click, including repeated reads of the same match.
Checks run before dispatch and before releasing loading or replacing the
snapshot. Logical cancellation cannot interrupt an in-flight HTTP call.
The worker still observes process, port and credential changes through the
LCU boundary. A silent account replacement without a new session or identity
observation cannot be inferred. No new identity polling for a complete
player, endpoint overrides or credential logging were added.

Save failure and Cancel keep the event loop and worker alive. Only final
exit or loop exit sets the shared close flag. The worker checks the flag
after wake, drops work on a closed sink and joins after sender release.
Patch uses its independent slot. Counter availability, automatic report
loads and write outcomes retain their existing handling.

## Local Core

The primary session used GPT-6.3 Astra Max, Codex CLI 0.179.0 and
PowerShell 7.6.11 on Windows. Both read-only GPT-6.3 Astra xhigh reviewers
independently compared the original listing with the 172 passing names
before the single test digest update in `scripts/lib/core.ps1`. All 165
original names and assertions remain. The CLI test adds acceptance of
the two history switches and rejection of malformed or combined switches.
No expected assertion was reversed or removed.

The seven additions in `src/stats/worker/tests.rs` cover the actual
scripted worker sequence, replay across retries and selections, player
and generation changes, queue pressure and shutdown, conflicting game
and cache ownership, incomplete identity and malformed rows, and a
post-read disconnect or lost delivery. The service and inbox tests use
finite GET scripts. Identity retry eligibility is deterministic, without
waiting for a wall-clock timeout.

The initial private development wrapper misparsed Cargo's argument
separator before invoking Cargo. Passing the argument list as one string
fixed the wrapper. The supported verifier was unchanged apart from the
reviewed test-name digest.

| Local command or Core step | Exit | Result |
| --- | ---: | --- |
| `cargo test --locked --offline -- --list` on the base | 0 | 165 names, matching the original ordinal digest |
| `cargo test --locked --offline -- stats::` | 0 twice | 14 original then 19 during development. Removed an unused test assignment reported in the second run. |
| `cargo test --locked --offline` and `cargo clippy --all-targets --locked --offline -- -D warnings` during development | 0 each | 172 passed, strict lint clean |
| `pwsh -NoProfile -File scripts/test-verification.ps1` | 0 | 36/36, including the intentional failed child. Separate same-count name substitution rejected. |
| `pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Core` | 0 | Fresh `target/q6647d8b07c80`, all seven steps below passed |
| `cargo fmt --all --check` | 0 | Clean |
| `cargo clippy --all-targets --locked --offline -- -D warnings` | 0 | Clean |
| `cargo test --locked --offline` | 0 | 172/172 |
| `cargo test --release --locked --offline` | 0 | 172/172 |
| `cargo build --release --locked --offline -v --message-format=json-render-diagnostics` | 0 | Native and static CRT records verified |
| `git diff --check` | 0 | Clean |
| `git diff --cached --quiet` | 0 | Empty index |

Both parallel test summaries had zero failed, ignored, measured or filtered
tests. The installed stable alias matched Rust and Cargo 1.100.1 for
x86_64-pc-windows-msvc, rustfmt 1.11.0-stable and Clippy 0.1.100. The
local profile selected MSVC 19.52.37029.0, linker 14.52.37029.0, SDK
10.0.26100.0 and static FreeType 2.15.0. The observed vcpkg checkout
was clean at `1a063e61fef35178469e1f944d9b9cf794e41205`. The original
build history of installed packages remains unknown.

Core ID `core-6647d8b07c8049a5913248ce3d714db2` records the dirty working
bytes at the merge with an empty index. Documentation is outside the build
digest. The 70 inputs include the new Rust file. The logs and candidate
stay private under the ignored local artifacts directory.

| Item | SHA-256 |
| --- | --- |
| Working inputs before and after | `6FDAFF501F28A12DD8836B60543E25B342397CB44979519971D8195E2EB13181` |
| Cargo.lock | `8FD38979689ADF1EE4DDF0D744ADF23806372C8FC5FA42F9D696CA5F47677ACA` |
| Test names in both profiles | `A9E60E82EAD609F269E4E3453824A84BD1552CD7E6C5AF86AAE0F8720C8E619D` |
| Native profile | `AD5EF6004E401F6447966102F94700D7DB082E2D29A8AB64919F3C362ECB1EF4` |
| Core receipt | `45F954F732C7C5E76C4EC9FC7B8462AB91A9E4B4C47522050E12EB6752246099` |
| Cargo output and sealed EXE, 6,610,944 bytes | `B8105F77F80934FB89968B186674D6188B6C506601756D70DAF8F8A53D481BDD` |

### Local simulation of CI policy

`pwsh -NoProfile -File tools/ci/test-hosted.ps1` exited 1 on the
GitHub-created merge, recorded as `ci-5a9a8fab4c174ff593074af5c5aa7704`.
Its positive operator case requires both Git headers to match one actor.
The author matched, but the merge committer was GitHub. The operator guard
correctly refused. No workflow, guard or test was weakened. The first
isolated clone attempt stopped on a sandbox signal-pipe error. A local
copy based on the identical second-parent tree with matching headers and
the same 70 working input hashes passed all 95 controls, exit 0,
`ci-20eaa0c6953e4d3fa8f25acff6b7cfe8`. The same command on the actual
source commit `bec5f71` then passed **95/95**, exit 0, receipt
`ci-a42d4a5bb3c2428cac8fa50823720112`. This checks simulated dispatch
and failure paths only.

## Windows Desktop

The shared event and admission paths justify all 16 Desktop groups,
including patch, preferences, input, rendering and idle checks. The
canonical static screen needs additional worker-driven history coverage
on both renderers.

The operator reserved the unlocked 120 DPI desktop. The local runner used
its exclusive mutex, last-input checks, physical coordinates, PID and HWND
ownership, point visibility and isolated APPDATA, LOCALAPPDATA and temp
directories. The supplemental driver used the same checks, sealed candidate,
per-process deadlines and preference comparisons. Posted Win32 messages
exercise actual Windows input delivery. The LCU data, identity changes,
rank reads and failures are scripted. No real client or provider was used.

The reserved driver ran the documented command below. The independent
Stats launches use only single, validated fixture switches.

```powershell
pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Desktop -CoreId core-6647d8b07c8049a5913248ce3d714db2 -DesktopReserved
```

The canonical command exited 0. Receipt
`desktop-26b8efbe70e34433ac0fdba8f75d1241`, SHA-256
`75EE256FC41BC063FFE4CD6FBC01F489E719DD3051380D096E737EDF01BD9082`,
binds all 16 passing groups and 65 expected exits (including 13
intentional rejections) to the Core EXE above.

| Coverage | Groups |
| --- | --- |
| Reference, interactions and recovery | counter, counter-guard, regress, pointer, timers |
| Native presentation and cache | dx-events, gl-events, second-dpi, gl, cache |
| Invalid arguments | window-guard, preference-guard |
| Minimized and simulated zero size | dx-perf, gl-perf, dx-perf2, gl-perf2 |

The 765×560 Stats PPM from `regress/stats` and all five cache cases
(cold, warm, checksum, truncated and OpenGL) matched
`7F81FBEA6FC4405ADB0324FD7EE14BEE078A99F8D67F1F75E043578603A670E1`.
The full image showed 20 games, the champion summary, player list and
shared rows. Contact sheets covered all 143 canonical PNGs. Checks
included localized and unsupported Counter identities, delayed recovery,
unconfirmed operations, enabled bot levels, capture uncertainty, save
dialogs, cancellation and restored controls. Of these, 101 matched the
earlier Phase 3 PNGs byte for byte. Differences were concentrated in
31 preference diagnostics, nine modal frames and two changing window
event counters. The raised OpenGL displaced release left the checkbox
empty and the checked state remained visible after reveal.

Both renderers delivered 86 synthetic worker notices during transitions.
DX11 presented 74 frames and OpenGL 73. Both observed 11 notices and
zero presentations while minimized. The two countdowns each presented
17 frames and then zero in the quiet interval. The patch fixtures showed
16.22 after timed, manual and minimized recovery.
All eight invalid-surface samples exceeded 30 seconds with two wakes,
two waits and zero expirations, redraws or presentations. CPU counter
deltas were zero on DX11 and 0.109375–0.203125 seconds on OpenGL.
These samples establish no performance gain.

### Offline history scenario

Use `--stats-test-history` for DX11 or `--stats-test-history-opengl` for
OpenGL. In the isolated window, click the indicated control and press
Enter once to release each completed worker read. A finite mock checks
the verb, path and body. A 30-second bound prevents a stuck fixture.
Neither test switch changes a live endpoint.

| Steps | Action and required result |
| --- | --- |
| 1–3 | Load on First and hold its success. Load on Second, click row 1 and hold detail. Both simulated reconnects must clear pending work. |
| 4–6 | Load three times on Current. Observe a zero count, a timeout, then two rows in order 42, 7. |
| 7–8 | Click row 1. Empty participants fail. The two held successes arrive after that error and must leave it intact. Retry row 1 to see game 42 and Gold IV. |
| 9–10 | Click row 2 for Flex and Silver III. Click row 1 again for the cached game. No second game read is scripted for the cache hit. |
| 11–12 | Refresh to order 7, 42. Require no selected detail until row 2 is clicked. The same ID now displays as match 2. |

The supplemental driver exited 0. Receipt
`stats-397bc65559fd42539ab6bb61e9935ea6`, SHA-256
`A7C409D0E97795D9BA4B834245D03C82661B4B1AEA85A2AA65039C0411D60329`,
links to the Core seal and EXE. It is separate from the 16-group receipt.
All four processes exited 0 with unchanged isolated preferences. The two
rank fixtures (`--stats-test` and `--stats-test-opengl`) each recovered
after four clicks. Each history fixture recorded exactly 12 ordered
clicks and Enter releases, two rejected old responses and a final
current-player frame with ID 42 at position 2. The history windows opened
at 785×522 and resized to 1080×650.

Visual review covered the 18 rank images and 50 history images, including
the disabled loading controls, zero count, timeout, preserved rows on
participant failure, both ranks, cleared selection and reordered result.
Of 34 DX11/OpenGL pairs, 33 matched byte for byte. Full-size inspection
and pixel comparison of `08-1-pending.png` found two different pixels in
the first KDA cell at x=148, y=160–161. The text, state and layout agreed.
The cause is undetermined. Both final frames matched. The scripts and
receipts were rechecked against the same 70 inputs before staging.
The scripted aggregate and participant statistics exercise the respective
views independently. They do not verify consistency between live endpoints.

## Independent review

Reviewer A checked architecture, session binding, delayed events, queues
and shutdown. Reviewer B checked ImGui equivalence, failure states,
privacy, inventory and Windows evidence. Both flagged the partial identity
and smoke sequencing issues. The updates also narrow untagged submission
to the worker, notify the window on worker exit, reject invalid payloads,
display successful zero counts, clear the preceding message on match
admission and exercise rank enrichment and cached reselection.

Both reviewers returned **PASS** after reading the actual 11-file change,
including both new files. Each independently verified the 70 inputs, both
172-test profiles, the candidate and the original executable, and 576
evidence files across the three receipts. Neither reported an unresolved
blocker. Both reviews were read-only.

## Limits

Hosted Core for this branch, hosted Desktop and live-client testing have
not run. The only historical hosted Core pass belongs to
`d4fd9133d0d3c68f72acb568a78b0e2ec1d37c5a`. Public release remains
unqualified. The [verification matrix](phase1-verification-matrix.md)
retains terminal-empty Honor, offscreen OpenGL readback, native mixed-DPI,
older Windows, automatic fallback, handle reuse, capture effectiveness and
live compatibility as separate questions.
