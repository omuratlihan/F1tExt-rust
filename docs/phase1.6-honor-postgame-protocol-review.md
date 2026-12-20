# Phase 1.6 — Honor and postgame protocol review

**REVIEW COMPLETE** on local Windows, 2026-12-17. Application behavior changed.
The proposed terminal meaning of zero votes with an empty player list remains
unproven. A client that never supplies better evidence can still leave Auto
lobby waiting. We kept that wait. We reproduced separate premature returns,
stale decisions and repeated requests offline and corrected those paths.

## Starting point and custody

The origin was [omuratlihan/F1tExt-rust](https://github.com/omuratlihan/F1tExt-rust).
The initial branch was `fix/f1text-capture-state` at
`840de6774a1133a05a800e5017ae793cbfcad909`, with an empty index. The seven
working files matched the [Phase 1.5 report](phase1.5-capture-exclusion-state.md).
Running `pwsh -NoProfile -File target/phase1.5-1799c012e7e3/verify.ps1`
exited 0. It verified 35 inputs, seven reviewed files, 50 screenshots, both
123-test profiles and the release executable
`D6BA0D1442B693242891DDDEE6CAF223732B2019DCECFE01E787A8DE3FC1F3B5`.
Those historical setter outcomes were simulated. The native probe read the
untouched window. Capture effectiveness, HWND recycling, older Windows, OpenGL
and live League behavior remain unverified.

The one local commit is `3821ce2184c44e4302204b5928af6a6a9b04aa29`,
`fix: report Windows capture preference and verified state accurately`.
Its parent is the starting SHA above. The verified tree is
`3344397ae32e57e5faac9b20cc5a322bf14ab277`. It adds
`docs/phase1.5-capture-exclusion-state.md` and `src/capture.rs` and modifies
`docs/rust-migration-roadmap.md`, `src/main.rs`, `src/preferences.rs`,
`src/ui.rs` and `src/windows_ops.rs`. The new branch
`fix/f1text-honor-postgame` began clean at that commit and HEAD remains there.

All evidence paths below are relative to the ignored
`target/phase1.6-c78a5803000b/` unless otherwise stated. See `baseline.log`,
`approved-blobs.txt` and `checkpoint.log`. The final run uses `final/` and
`binary.sha256`. Earlier development runs in `first-suite/`, `second-suite/`,
`preview/` and `targeted.log` have different inputs and are excluded from
acceptance.

## What the sources establish

Public sources were consulted on 2026-12-17. The hosted schemas are moving
references. The version label belongs to the viewer. No live client version
was measured.

| Source and provenance | Evidence and limit |
| --- | --- |
| [Riot developer documentation, League Client API](https://developer.riotgames.com/docs/lol#league-client-api) | Riot describes the desktop protocol as unsupported for third parties and gives no documentation or change guarantees. The Game Client API is separate. |
| [Riot Honor Guide](https://support.riotgames.com/en-us/league-of-legends/rewards/league-of-legends-honor-guide) and [14.19 patch notes](https://www.leagueoflegends.com/en-us/news/game-updates/patch-14-19-notes/) | Player-facing rules include multiple recipients, either team and one irreversible vote per recipient. They establish no DTO lifecycle, polling order or terminal value. This tool still selects only its existing teammate targets. |
| [KebsCS viewer, client 26.20](https://lcu.kebs.dev/swagger) and [community Swagger](https://raw.githubusercontent.com/KebsCS/lcu-and-riotclient-api/main/lcu/swagger.json) | Definitions `LolHonorV2Ballot`, `LolHonorV2VotePool`, `LolHonorV2VoteCompletion` and the two v1 GET routes expose allies, opponents, game ID, honored players, pool votes and separate completion game ID and `fullTeamVote`. They supply no freshness, required sequence, unique ballot ID, idempotence, exact budget interpretation or terminal-empty rule. |
| [Mingwei Samuel schema](https://www.mingweisamuel.com/lcu-schema/lcu/openapi.json) | This different public snapshot lists `eligiblePlayers` and `gameId` for the ballot. It illustrates schema drift. It cannot resolve current live behavior. |
| [HTTP semantics, RFC 9110 section 9.2.2](https://www.rfc-editor.org/rfc/rfc9110.html#section-9.2.2) and [Phase 1.3](phase1.3-automation-error-recovery.md) | Automatic replay of a non-idempotent request needs evidence of safe repetition or nonapplication. The local Outcome contract treats HTTP 500 and transport loss as unknown. A response code cannot establish an irreversible vote's external effect. |
| Checkpoint tests in `src/honor.rs` and `src/postgame.rs` | These are local scripted application contracts. They establish reachable paths and intended behavior. They are neither recorded server traffic nor authoritative Riot guarantees. |

## Investigation and decisions

At the checkpoint, `honor.rs` lines 24–46 and 83–107 treated
`votePool.votes` as the total budget. The worker subtracted the distinct union
of locally acknowledged and server-listed recipients with saturating arithmetic.
It tested empty options and unchanged budget **before** zero remaining. With
zero and no allies it returned pending. The existing
`initially_empty_player_list_does_not_complete_honor_before_allies_arrive`
passes zero/empty, one/empty and one/ally through that code. It expects one
vote only at the last step. The older terminal-zero test has a populated
ally list. Reordering the checks would discard the valid later ballot.
A positive budget with recorded recipients also needs care. Following partial
success, a temporary empty list could previously finish the batch.

The independent manual gate at checkpoint `postgame.rs` lines 305–339
released on zero alone or two empty lists. A later session GET could then
lead to a POST without rechecking the ballot. This contradicted the Auto
lobby help in `src/ui.rs` and the existing provisional fixture. Both modes
also collapsed missing, malformed and explicit zero IDs into the same
EndOfGame decision. `Lcu::request` maps a successful empty response to JSON
null. This gave the bad decision a concrete input independent of any guess
about live ballot timing.

| Input or transition | Previous interpretation and evidence | Final decision and coverage |
| --- | --- | --- |
| Config and entry | The stats UI supplies a connected player, client binding and generation. The ready worker uses a separate connection. | Saved flags and defaults stay unchanged. Preferred lobby teammates exclude self and bots and remain session-local. Worker fixtures exercise both flags, either alone and both disabled. |
| GameStart, InProgress, Reconnect | Gameflow session tracks the game. A repeated active phase could clear an ended game's receipts. | Track matching positive identity. A stale same-game active phase cannot rearm a write. ChampSelect retires active tracking. An observed return after missing the intermediate phases can still schedule the existing review. |
| WaitingForStats, PreEndOfGame, EndOfGame | Honor polling is eligible only in the last two phases. The independent lobby/report scheduler considers all three. | Retain the two-second Honor and one-second lobby gates and phase wakeups. Require a matching session phase and positive game ID for a vote batch. Skip and Play Again require a fresh matching session at dispatch. |
| Missing, malformed or failed read | Incomplete votes or allies generally waited. A malformed history looked empty. An absent game could fall through to the old game. | Retry reads on the existing schedule. Missing budget, invalid rows, contradictory aliases, invalid identifiers and regressed history cannot authorize a vote. A positive fallback ballot can identify the match for tracking. A missing session ID cannot authorize a POST. |
| Active zero/empty, positive/empty, repeated identical snapshots | Auto honor waited on initial emptiness. Manual mode could release, even with partial data. | Both wait for stronger evidence. No timeout resolves Honor. The combined worker regression waits, then sends one scripted vote and one Play Again in the EndOfGame sequence. |
| Populated zero or current recorded recipients | Existing local cases cover zero with a named ally and already-recorded votes. Pool meaning remains undocumented. | Preserve these local cases. Recheck observation-only evidence, withdraw it on contradiction and avoid initiating a new batch from a reopened observation. Manual fallback still requires numeric JSON zero and populated valid allies. |
| Manual completion, active automatic ballot | A matching manual completion ID suffices in existing tests, including `fullTeamVote=false` and omission. | Preserve that convention. Reject malformed flags and stale IDs. Active Auto honor cannot use completion metadata to jump past its worker. Recheck before dispatch, including mode changes. |
| Closed ballot | The fixture uses explicit game ID zero, a pool and empty allies at EndOfGame. | Require the explicit closure shape, no populated opponents and fresh confirmation. This independent exit can still let the client move on after an uncertain vote. It proves no vote success. A reopened active ballot blocks the queued return. |
| Partial or uncertain vote | An error could trigger another POST, potentially to a different teammate. Resetting the ballot could discard prior recipients. | Keep acknowledged targets and the union of valid recipients seen by either reader as a veto. Require a consistent current history. Stop the batch on rejection or uncertainty. An explicitly unsent preparation can recover. |
| Skip, Return, Verify | An acknowledged Play Again already entered verification. A timeout or HTTP 500 could cause replay. | Keep acknowledgement separate from observed lobby arrival. Stop on ambiguous dispatch. A prior Skip receipt cannot rearm on toggle. The existing 120-second transition deadline only stops work after the Honor gate. A long manual wait still works. |
| Lobby, Matchmaking, ReadyCheck, None | Phase exit could end waiting independently of Honor. A home transition could make Play Again invalid. | End the lobby sequence on observed return. Name the observed phase for Matchmaking or ReadyCheck. Home stops the path or waits for an accepted return to time out. No fabrication of Honor completion, lobby creation or stats dismissal. |
| Revision, disconnect, player replacement, shutdown | Unscoped Honor text and late results could enter another UI context. Generation could change during a read. | Pin the worker generation. Check revision, shutdown and live binding at dispatch. Revalidate after reads. Scope notices, clear obsolete UI state and keep match review tied to the owning session. Republish a suppressed outcome without repeating the write. |

### Operation inventory and ownership

* The ready thread reads `/lol-gameflow/v1/gameflow-phase`. Honor and the
  postgame tracker read `/lol-gameflow/v1/session` and
  `/lol-honor-v2/v1/ballot`. Manual mode can read
  `/lol-honor-v2/v1/vote-completion`. Display enrichment may read the existing
  cached summoner route and champion summary. No completion or Honor-skip
  mutation was added.
* The only three automated writes in this sequence remain POST
  `/lol-honor-v2/v1/honor-player`, POST
  `/lol-pre-end-of-game/v1/skip-pre-end-of-game` and POST
  `/lol-lobby/v2/play-again`. Vote selection retains preferred order then the
  existing random order among eligible teammates, the HEART payload and the
  current budget calculation. Skip runs only in the two pre-end phases.
  Play Again requires EndOfGame. The manual Pass match end control is separate.
* MatchEnded can enqueue the existing read-only match history and reported
  players load once per tracked match. Report submission remains a separate
  user action. The UI checks the current pending game before using a response.
* The existing `Lcu::automate` prepares an authenticated request, refreshes
  the connection and checks current ownership before sending. HTTP 2xx
  acknowledges the request without decoding an irrelevant body. HTTP 401/403
  indicates access rejection. Other HTTP errors, transport failures and
  timeouts are uncertain. A cancelled dispatch does no work. Only pre-send
  failures can follow the bounded preparation retry path. The cap is three
  consecutive failures per operation. Existing reconfiguration can rearm an
  unsent lobby operation.
* The worker retains a bounded veto for the most recent 16 player/game pairs
  per tracker. No credentials or UI history enter that list. Same-owner
  reconnects retain duplicate guards and require new observations. A new
  owner gets separate runtime state. There is no reliable unique ballot ID.
  Process restart, eviction, server-side races and reused IDs limit any
  deduplication guarantee. A last-moment ownership check cannot physically
  cancel a request already sent or guarantee exactly-once execution.
* The production LCU transport is unchanged. HTTPS loopback, route checks,
  local authentication, the existing local certificate exception, disabled
  proxy and redirect handling, and bounded network timeouts remain in force.
  The additional request scripting and callback are test-only.

## Files and regression evidence

The unstaged review changes five Rust files. `src/honor.rs` validates ballot
inputs, retains recipients and separates observations from dispatch receipts.
`src/postgame.rs` contains the combined worker step, session and exit checks,
operation guards and most new tests. `src/ready.rs` supplies the existing
binding, revision and shutdown context. `src/main.rs` checks event ownership,
clears stale text and provides two fixed offline rendering cases.
`src/lcu.rs` adds only test support for ordered scripted outcomes and
invalidation. The other two files are this report and the roadmap. Cargo
inputs, native code, graphics, preferences, game actions, network policy,
earlier automation logic and historical reports are unchanged.

### Reproduction

Before changing production code, six added tests ran against the checkpoint.
The restricted mock enforces method, endpoint, body and order. It fails on
unexpected or unconsumed steps. `reproduction.diff`, `before-command.log` and
`before.log` preserve the test-only patch, command and six failures.
The same six names pass on the final tree. Later review exposed a missing
recipient guard even after a previously observed zero. The follow-up test
failed on an unexpected request before the last correction
(`review-before.log`) and now passes (`final/review-case.log`).

| New test in `honor::tests` or `postgame::tests` | Evidence |
| --- | --- |
| `manual_loading_ballot_waits_through_repeated_zero_and_then_populated_reads` | Originally left the Honor stage on the first zero/empty read. Now one waiting notice and no write. |
| `incomplete_responses_cannot_substitute_for_an_explicit_closed_ballot` | Originally treated null as closed. Exercises malformed, partial, string-zero budget and failed reads in both modes. |
| `missing_game_or_conflicting_phase_cannot_authorize_a_queued_return` | Originally attempted a POST in place of the next GET. Missing fallback identity and conflicting phases now block it. |
| `lost_play_again_response_never_replays_the_request` | The original retry demanded another request. Now one attempt and one unknown notice. |
| `malformed_vote_history_is_not_an_empty_list_of_prior_votes` | Originally tried to write after malformed history. Covers aliases and padded IDs. |
| `ambiguous_partial_batch_survives_empty_data_reset_and_repeated_ballot` | Originally marked game 42 complete. One acknowledged target and one ambiguous target stay unresolved with no replacement. |
| `a_disappearing_server_recipient_cannot_be_voted_for_again` | Missing, empty and alternating A/B histories remain pending until current evidence contains the union. |
| `worker_preserves_the_loading_sequence_then_votes_and_returns_once` | Real scheduling step, disabled then both enabled. Two loading checks precede one vote and one return followed by observed Lobby. |
| `obsolete_ballot_between_votes_and_shutdown_before_return_cancel_remaining_dispatches` | The mock invalidates ownership after ballot GET, first vote or final session GET. Dispatch counts are zero, one and zero. |
| `honor_only_scopes_lost_replies_to_player_and_game_across_reconnects` | Seven controlled samples, three sends in distinct contexts. No stale ballot or guard transfer to another owner. |
| `rechecks_manual_completion_and_closed_ballots_before_dispatch` | Late reopened ballots, invalid flags, malformed ID, mode switch and failed recheck all prevent action. |
| `ambiguous_or_rejected_skip_and_return_survive_toggles_and_reconnect` | Each operation dispatches once per 403, 500 or timeout scenario. |
| `conflicting_same_game_read_withdraws_zero_vote_permission_without_starting_a_new_batch` | Revalidates observation-only zero. A later positive ballot cannot trigger a return or a new vote batch. |
| `recipient_seen_only_by_the_lobby_read_vetoes_a_later_vote` | A separate lobby GET sees the recipient before the Honor poll. No duplicate vote. |
| `honor_only_remembers_new_recipients_after_an_observed_zero_and_game_switch` | Newly recorded A survives a different game and a return to 42 as a veto. No send. |
| `revision_during_return_republishes_unknown_result_without_replaying_or_losing_review` | A suppressed warning returns on the next valid revision. One review event and one attempted return. |

The combined tests run the production worker step after the phase read,
using synthetic JSON, explicit monotonic times and mocked HTTP outcomes.
Lower-level tracker tests inject a known game or receipt. The mock counts
dispatches separately from preparation failures. Temporal order comes from
the scripted queue. No test contacts League or measures server-side effects.
The original ready and LCU tests continue to exercise actual revision, closing
and weak binding guards. The tests do not simulate every thread interleaving.

### Original tests and justified changes

`original-tests.txt` lists all 123 earlier names. Both profiles retain them.
`coverage.ps1` compares each test against the checkpoint after normalizing
line endings. It checks the complete name set and an explicit list of ten
reviewed differences. The other 113 bodies are identical. See
`final/coverage.log`, `final/original-test-bodies.sha256` and both profile
lists for names and hashes. No original tests were removed or ignored.

| Original names | Old contract and reviewed replacement |
| --- | --- |
| `feedback_resolves_champion_ids_and_keeps_every_successful_vote` | The exact output began with “Honored”. It now says “Honor requests acknowledged”. Both targets, order, source tags, champion names and missing target remain asserted. |
| `closed_honor_ballot_at_end_of_game_allows_return_without_an_honor_target`, `waits_for_manual_honor_then_returns_once_without_dismissing_stats`, `manual_honor_can_take_longer_than_the_transition_timeout` | Each used one earlier closure or completion read. Each now scripts a second identical GET at dispatch. The single return, absence of dismissal and 180-second manual wait remain. |
| `partial_failure_keeps_honor_open_and_retries_only_the_unsent_target`, `incomplete_ballot_and_failed_honor_block_return_until_the_retry_is_acknowledged` | Both previously replayed a vote after HTTP 500. The retry now follows a simulated pre-send preparation failure. Acknowledged recipients stay excluded. Separate 500 tests stop the batch. |
| `errors_retry_but_an_acknowledged_return_is_never_sent_twice` | The old test retried a timeout. A preparation failure now precedes the one actual send. The original timeout is independently covered as unknown. |
| `failed_sequence_skip_is_capped_and_never_attempts_play_again_early`, `toggle_rearms_rejected_actions_but_preserves_an_acknowledged_return` | The old tests repeated 500s. Three unsent preparations now exercise the cap and explicit reconfiguration. Acknowledged or ambiguous operations cannot rearm this way. |
| `three_http_500_errors_stop_and_name_the_action_while_idle_startup_sends_nothing` | The old script expected three 500s from one game. Three distinct games each receive one 500 and one named unknown notice. Idle still sends nothing. |

### Windows commands and results

The local session used Windows 11 Pro x64, build 26300.10251, Rust and
Cargo 1.100.1, Clippy 0.1.100, x86_64-pc-windows-msvc, MSVC 19.52.37029,
Windows SDK 10.0.26100.0, vcpkg 2026-11-30 and FreeType 2.15.0 on
x64-windows-static with static CRT. See `final/tools.log`. No installation
or dependency change was needed. The primary used the existing local
session with `gpt-6.3-astra` and `max` recorded in `final/session.log`.

Commands ran from the repository root. In the PowerShell examples,
`$e = 'target/phase1.6-c78a5803000b'` and
`$exe = 'target/release/f1t-rust.exe'`. Cargo tests used
`$e/isolated-tests` as APPDATA. The GUI harness creates separate fixture
directories and sets APPDATA per process.

| Command | Exit and evidence |
| --- | --- |
| `cargo fmt --all --check` | 0 |
| `cargo clippy --all-targets --locked -- -D warnings` | 0, no findings |
| `cargo test --locked -- manual_loading_ballot incomplete_responses missing_game_or lost_play_again malformed_vote_history ambiguous_partial_batch` | 101 before, 0 after, all six passed |
| `cargo test --locked honor_only_remembers_new_recipients` | 101 on the intermediate revision, 0 after correction |
| `cargo test --locked -- honor:: postgame::` | 0, 40 passed |
| `cargo test --locked` and `cargo test --release --locked` | 0 each, 139 passed per profile, zero failed or ignored |
| `cargo build --release --locked` | 0, SHA-256 `EBF391601D9CB6273F63F23E9AB055FBAC89EA0F0038237242DB86FF1A1828BF` |
| `pwsh -NoProfile -File "$e/coverage.ps1"` | 0, 123 original and 16 added names per profile |
| `pwsh -NoProfile -File "$e/regress.ps1"` | 0, all eight component scripts exited 0. The three deliberate malformed command lines each exited 1. |
| `git diff --check` and `git diff --cached --quiet` | 0 each. New Markdown also checked separately. |
| `git diff --no-index --check -- /dev/null docs/phase1.6-honor-postgame-protocol-review.md` | 1 for the added file, zero whitespace diagnostics. UTF-8 and local document links also passed. |

### Windows GUI and prior workflows

The same final executable produced every acceptance frame. The Windows
harness used process-owned fixture windows, synthetic data, isolated
preferences and Direct3D 11. The two added cases reuse the existing offline
capture entry point. They inject display outcomes into the actual Game view
without starting a client worker. Request counts come from the worker tests
above. All positive command lines exited 0. The scripts and individual
stdout, stderr, action and result logs are retained beside the images.

| Actual arguments after `$exe` | Result and files |
| --- | --- |
| `--capture-layout $e/layout/stats.ppm --no-font-cache` | Normal Stats passed at 765 × 560. `layout/stats.png` visually checked. PPM matches Phase 1.5, SHA-256 `7F81FBEA6FC4405ADB0324FD7EE14BEE078A99F8D67F1F75E043578603A670E1`. |
| `--preferences-test` | All three workflows passed. `preferences/` preserved the malformed ten bytes and timestamp through Cancel, repeated close, Escape, failed Retry and discard. `preferences-retry/` saved the edit and retained the unknown field. `writable/` verified protection after writability returned. See the additional check below. |
| `--patch-test` | Automatic and manual recovery passed, one synthetic 16.22 request each. `automatic/` and `timed/` include five unchanged frames. Manual click completed at 1,398 ms and the loading frame at 1,579 ms. |
| `--capture-automation CASE $e/automation/CASE.ppm` | 9/9 passed for ack, confirmed, reject, unknown, stale, instant, late, ban and chat. All nine PNGs matched. Each script used 16 samples and one simulated write. The old sample Honor text in those fixtures is unrelated to the tested operation. |
| `--bot-test` | `bots/` contains 13 unchanged frames. Exactly one simulated MEDIUM POST for champion 22, team 100, MIDDLE, empty bot UUID. No invalid POST. |
| `--capture-state-test CASE` | 5/5 passed for off, rejected, unavailable, removal and mismatch. All 14 Settings frames matched. The fixture checked request order and used simulated setters and readbacks only. The earlier native probe was omitted. |
| `--capture-automation CASE $e/postgame/CASE.ppm` | The two real 765 × 560 Game renders are `postgame/honor-lost.png` and `postgame/lobby-lost.png`. Visual inspection confirmed readable timeout uncertainty, waiting for Honor and stopped Play Again text without clipping. These are injected examples with zero client operations. |
| `--capture-state-test`, `--capture-state-test typo`, `--capture-state-test off --bot-test` | Each rejected with exit 1, as expected. No fixture preferences created. |

`final/compare.csv` compares all 50 historical PNGs. All 42 outside
preferences are byte-identical. The eight preference images contain changed
temporary paths or process IDs. `final/pixel-comparison.log` and visual
inspection also showed a different first dialog background and an unchecked
box in the first Escape frame. That run did not observe the checkmark before
Escape, so the cause of the discrepancy is unknown.

`pwsh -NoProfile -File "$e/confirm-escape.ps1"` exited 0 on a fresh fixture.
The follow-up explicitly verified the checkbox before and after the click
and after Escape. `prefs-check/initial.png`, `edit.png` and `escape.png`
showed 0, 33 and 33 bright checkmark pixels. The checked edit and Escape
images matched byte for byte. The dialog was inspected too. Original bytes
and modification time survived the repeat. All 56 acceptance screenshots
include the original run, these four checks and the two new postgame views.

## Independent review and scope

Two separate read-only reviewers ran as `gpt-6.3-astra` with `xhigh`.
Both challenged the interpretation before implementation and checked the diff,
changed test expectations and evidence. Neither performed account operations,
file edits or Git mutations.

* The protocol reviewer confirmed the temporary-empty counterexample and the
  difference between malformed ID and explicit closure. Follow-up findings
  led to strict numeric parsing, conflicting-alias rejection, retention of
  alternating server history and a shared veto for both ballot readers.
* The postgame reviewer identified stale dispatch, ambiguous replay, latching
  of provisional decisions, ownership of late UI events and the risk of losing
  a review event during a revision. The worker now rechecks the gate,
  separates review delivery from transient notices and restores suppressed
  outcomes. Both reviewers identified the remaining history gap after a
  previously observed zero. Its regression failed before the final fix.
* Initially retaining retries for explicit 500s would have preserved several
  older expectations. Both reviews and the existing Outcome policy supported
  changing them because no evidence proves nonapplication. Genuine pre-send
  recovery and bounded attempts remain covered.

Both reviewers cleared the final source and evidence, including the last
game-switch regression. Neither reported an outstanding scoped blocker.
They checked the manifests independently of the supplementary script.

## Final integrity and limitations

`final/results.log`, `regression.log` and the individual logs tie commands
to the tested tree. `final/tested-sources.csv` records SHA-256 for all 35
source and build inputs before validation. `final/reviewed-files.csv`
covers the seven review paths. `final/screenshots.csv` covers 56 PNGs.
The final `pwsh -NoProfile -File "$e/verify.ps1"` run exited 0. It verified
all three sets, the executable, 139 supporting records, exit logs, both
profiles, names, HEAD, index and scope. See `final/verify.log` and
`final/seal.sha256`. An initial invocation of that supplemental script
exited 1 because PowerShell bound a search pattern as a path. Explicit
argument names fixed the verifier. Application inputs were unchanged.

The branch remains `fix/f1text-honor-postgame` with five modified Rust files,
the modified roadmap and this new report. Phase 1.6 is unstaged and
uncommitted. No push, merge or publication took place.

**Residual question.** No evidence establishes whether an indefinitely
empty list with a zero pool can be a genuine final ballot, whether the pool
always counts total or remaining votes, or how long completion metadata and
explicit zero IDs remain fresh. Repeated identical reads cannot supply that
missing contract. Releasing on a timer could skip a later valid ballot.
A versioned Riot specification or redacted read-only sequences of phase,
session, ballot, vote completion and normal phase exit from the same game
would help distinguish loading, no eligible players, exhaustion and manual
skip. Such evidence should cover multiple builds and distinguish old from
current matches without retaining identifiers or credentials.

The verdict covers the offline corrections and the completed review of that
ambiguity. No live client, account, server mutation, OpenGL, native capture
effectiveness or performance claim follows from these checks. Phase 1.7
remains a proposal only.
