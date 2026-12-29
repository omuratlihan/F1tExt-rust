# Historical Rust migration roadmap

The [current Windows program](autonomous-program.md) supersedes the proposed
UI migration. Production keeps Dear ImGui, the Direct3D bridge and FreeType.
The separate egui Stats branch is an experiment. The following sections
retain the original proposals and qualification history.

The target is application-owned code in Rust. Retain the services and their tests.
Move the Windows UI to egui/eframe and retire the application's C/C++ GUI build
chain only after parity is demonstrated.
Win32 integration remains in scope. The [Phase 0 baseline](phase0-baseline.md)
records the starting revision, observed limitations and source references.

**[Phase 2E.A](phase2ea-integration.md) reached main in PR #2.**
The merge at `e56c0d23829633e23895e1f68271a95ce1d37f29` and the
[Phase 3B branch](phase3b-stats-history-presentation.md) have separate
qualification records. The single hosted Core pass applies only to the
recorded source commit. Further hosted runs, merges and releases require
separate owner authorization.

## 0. Establish the baseline

Record the worktree and SHA, inspect the Windows toolchain and run formatting,
strict Clippy, locked release tests and the locked release build in sequence.
Use the isolated synthetic Stats capture for an interactive Windows check.

**Acceptance** requires a result or a specific blocker for every check and a
known revision for comparison. The Windows run at `199da0e311e98fe193295783f24b15e0193e6207`
passed formatting, all 79 release tests, the release build and one visually
verified Direct3D 11 Stats capture. Strict Clippy failed with 10 diagnostics
under Rust 1.100.1. The [original findings](phase0-baseline.md#strict-clippy-findings)
remain recorded against that commit.

**[Phase 0.1](phase0.1-clippy-cleanup.md) is complete.**
Formatting and strict Clippy passed with zero remaining diagnostics. Both debug
and release passed the same 79 tests. The release build and fresh synthetic
Direct3D 11 capture passed, including visual comparison with Phase 0.
The verified files were subsequently checkpointed locally at
`65270ad470ec784bcc295f3dc65a002771e03db5`.

## 1. Stabilize verified behavior

Keep each fix small and pair it with a regression
that exercises the observed failure. Reuse queued `Lcu::mocked` requests,
temporary preferences folders and explicit time inputs.

**[Phase 1.1](phase1.1-preferences-exit.md) passed locally** and was
checkpointed at `d75b103ff5635e3e1673c007765eb0fc53ae9fef`.

**[Phase 1.2](phase1.2-patch-metadata-recovery.md) passed locally on the working tree.**
Both profiles passed all 83 previous tests and seven new regressions.
Direct3D 11 checks covered automatic and manual patch recovery, the Stats
layout and the Phase 1.1 preference decisions using isolated fixtures.
The verified files were checkpointed locally at
`d1801aea5c88c290bfec6a8c01e264c3c970ecce`.

**[Phase 1.3](phase1.3-automation-error-recovery.md) passed locally on the working tree.**
Debug and release each passed 90 previous tests and 14 new regressions.
Nine offline Direct3D 11 captures covered distinct automation outcomes,
including a lost response and an obsolete rejection. The Stats layout,
preferences recovery and patch recovery checks passed again.
The verified files were checkpointed locally at
`92fde186002706ab1af645585d83d87442123328`.

**[Phase 1.4](phase1.4-bot-difficulty-validation.md) passed locally on the working tree.**
Both profiles passed 104 previous tests and ten new regressions.
An isolated Direct3D 11 window exercised the bot controls. One valid click
produced one simulated POST. Invalid levels and obsolete lobbies produced
none. Stats, preferences, patch recovery and all nine automation checks
passed again. The verified files were checkpointed locally at
`840de6774a1133a05a800e5017ae793cbfcad909`.

**[Phase 1.5](phase1.5-capture-exclusion-state.md) passed locally on the working tree.**
Settings separates the Windows capture preference, the result of the last
request and the value Windows returned for this window. Both profiles passed
the 114 prior tests and nine new regressions. Five isolated Settings cases
used simulated responses. A read-only Windows check observed the untouched
window. Capture effectiveness remains untested. The verified files were
checkpointed locally at `3821ce2184c44e4302204b5928af6a6a9b04aa29`.

**[Phase 1.6](phase1.6-honor-postgame-protocol-review.md) reached REVIEW COMPLETE.**
The Windows offline review corrected premature Auto lobby decisions,
ambiguous POST retries and stale ownership or feedback. The regression
fixture supplies a zero pool and empty lists before a populated ballot.
None of the reviewed sources establishes when that shape is final.
Both modes keep waiting without stronger evidence. A game that stays empty
can therefore wait until the client leaves postgame. Optional future
verification needs versioned, redacted, read-only sequences spanning ballot,
vote completion and gameflow, or an authoritative field and ordering contract.
No live semantics were verified.

**[Phase 1.7A](phase1.7a-window-performance-dpi.md) passed Windows offline acceptance.**
The continuous redraw path could reuse an expired deadline when a minimized
window had no client area. Ordinary idle already waited. The correction
keeps background deadlines independent of rendering and stops an expired
draft timer after its last frame. Interactive geometry uses logical units
and the renderer maps them to physical pixels. The report separates native
125% coverage from synthetic scales on the same display. Both Direct3D 11
and explicitly selected OpenGL ran locally. Native mixed-monitor moves
and automatic fallback after initialization failure remain unverified.
The six verified files were checkpointed locally at
`a1869f2a9da77b4061ada0289988179a88dcbcec`.

**[Phase 1.7B](phase1.7b-counter-identity-compatibility.md) corrected Counter identity.**
Locked opponent IDs resolve through 173 reviewed Data Dragon 16.24.1 and
Lolalytics 16.24 link pairs. The display name can change without changing
the lookup. Unknown or conflicting identities cannot generate a guessed
URL. Two public page contexts were checked separately from the offline
Windows fixture. New champions require a reviewed mapping update.

| Change | Behavioral evidence |
| --- | --- |
| Recover from a failed close save (verified) | Four new regressions passed in both profiles. Windows fixture runs confirmed Retry, Cancel, Escape, repeated close and explicit discard. Invalid bytes survived. Retry after a temporary obstruction saved the edit and retained an unknown field. |
| Load player and patch independently (verified) | A failed patch read retained the player and statistics. Both timed and manual retries recovered the selected matchup in the same session. Controlled late replies could not overwrite newer metadata or results. |
| Surface automation outcomes (verified offline) | Distinguish HTTP acknowledgement from observed effect and unknown outcome. Keep accept, immediate and late pick/ban, swap, bench and chat receipts scoped to the operation. Reject stale updates. A simulated lost reply did not repeat the same write. Later configured chat slots remained eligible. |
| Validate bot levels (verified offline) | Filter by the selected bot's exact advertised levels and recheck the current lobby and catalog before POST. Missing, empty and invalid metadata grant no support. A stale job cannot reuse a refreshed catalog. |
| Report capture exclusion accurately (verified offline) | Show startup rejection, missing readback, differing values and failed removal. A user can request removal even if the preference is already unchecked. No background retries. |
| Honor and postgame review (verified offline) | Recheck provisional evidence against the current game, preserve recorded recipients and stop after an uncertain write. All 123 preceding test names and 16 new regressions passed. The report identifies ten revised test bodies. |
| Redraw and DPI (verified offline) | All 139 earlier tests and four new tests passed in both profiles. Across three actual minimized continuous samples per build, median process CPU fell from 26.844 seconds per ~30 seconds to below counter resolution. No visible-mode improvement is claimed. |
| Counter naming and localization (verified offline) | Both profiles passed all 143 prior tests and ten new regressions. Seven rendered states covered a locale change, punctuation, unsupported ID, delayed response, recovery and cache reuse. |

The nine Phase 1.7B files were checkpointed locally at
`492dbcc0c3d117173e049ae9fce6a1d6ea5ec368`.

**[Phase 1.8](phase1.8-integrated-reliability-audit.md) passed local Windows
and offline acceptance.** Phase 1 closes for that scope. The audit reproduced both
backup failure symptoms with shared test paths and fixed exclusive fixture
ownership. Startup replay of a synthetic F4 explained two new DPI driver
failures. The historical backup paths, Escape screenshot and missed DPI
clicks remain unexplained. Track offscreen OpenGL readback separately
from observed visible behavior. The 157-test baseline includes all 153
earlier tests. See the [verification matrix](phase1-verification-matrix.md)
for release risks, scope limits and the Phase 2 proposal. Preserve
conservative handling of terminal-empty Honor ballots. Native mixed-DPI
transitions, older Windows, actual HWND reuse, automatic fallback and live
interoperability still need separate evidence. No GUI migration has begun.

**Accept each fix** when the regression fails before the change and passes
afterward. Run the full locked suite and record any remaining conditional risks
with their missing evidence.

## 2. Make Windows checks reproducible

Phase 1.8 was checkpointed locally at
`45de2529f7a144bf439bec6f37a15a130f8c6d4f` with the nine reviewed paths.
**Phase 2A passed local Windows and offline acceptance.**
Use [local verification](local-verification.md) for the maintained Core,
reserved Desktop and candidate commands. The [Phase 2A record](phase2a-local-verification-artifacts.md)
distinguishes measured inputs from unknown native build history. Its scope
is one local Windows profile. Clean-machine reproduction remains a later gate.
Phase 2A was checkpointed locally at
`20200c8d1c23d318df28d7572bba38d49e61d3c3`.

**[Phase 2B](phase2b-local-ci-draft.md) completed local draft preparation.**
The manual Windows Core/tooling draft is inert and passed local static checks.
The [activation handoff](ci/local-draft-contract.md) deferred hosted execution
at that stage. Resolve the exact MSVC installation and image selection, qualify
a fresh static native build without binary caches and demonstrate a clean
Windows checkout before claiming reproducibility. Only an explicitly authorized
successful hosted run with the reviewed SHA and a run link can qualify hosted
Core. Keep Desktop separate on a reserved interactive machine and bind any
artifact decision to the tested bytes. Publication remains unqualified.
Carry the local verification requirement into every handoff.

**[Phase 2C](phase2c-github-sync-preflight.md) synchronized the branch and completed activation planning.**
The seven Phase 2B files were checkpointed on
[`ci/f1text-core-draft`](https://github.com/omuratlihan/F1tExt-rust/tree/2fb3d5e3ed0041ac082edbdf0bcccb63f945b2f4) at
`2fb3d5e3ed0041ac082edbdf0bcccb63f945b2f4`. Earlier IDs in this roadmap
describe the original local history. The email correction preserved each
tree. The corresponding Phase 2A parent is now
`4e3d85a4d8215e2cafcef24a41f8291a1f164686`. The remote integration SHA
matched the local checkpoint after one authorized push. The default branch
stayed at `199da0e311e98fe193295783f24b15e0193e6207`. The draft stays inert.
Default-branch integration and a single hosted qualification require separate
owner approvals.

**[Phase 2D](phase2d-windows-core-ci.md) follows the first Phase 3 slice.**
The [manual candidate](ci/local-draft-contract.md) replaces the inert draft.
Default-branch registration passed. The first hosted preparation failed before
Core. [Phase 2D.1](phase2d.1-bootstrap-diagnostics.md) improves diagnostics.
The second run exposed a compiler and linker revision mismatch before
native acquisition. [Phase 2D.3](phase2d.3-hosted-msvc-compatibility.md)
keeps the local pin and defines one separately gated hosted pair.
[Run 50584899425](https://github.com/omuratlihan/F1tExt-rust/actions/runs/50584899425)
then passed for `d4fd9133d0d3c68f72acb568a78b0e2ec1d37c5a`. The integration
preserves the first Stats extraction and the manual workflow. Desktop
stays local and further Stats extraction is outside this handoff.

## 3. Separate the smallest shared core

**[Phase 3](phase3-shared-core-stats-worker.md) passed locally for the first slice.**
The ImGui frontend now uses `stats::worker` for serial dispatch, session
changes and result routing. Core and all 16 Desktop groups passed, along
with offline Stats reconnect and recovery on DX11 and OpenGL.

**[Phase 3B](phase3b-stats-history-presentation.md) isolates match history and detail.**
The existing ImGui screen reads a borrowed snapshot. The shared state tracks
admission, loading, empty results, selection, failure and explicit retry.
Match receipts belong to one player, generation and request. Other workers
and the rest of the model remain separate work. Keep the blocking clients,
channels and existing service modules. Leave widgets, window events, rendering,
font resources and clipboard adapters with the frontend. Isolate the
`winit::Window` dependency in capture exclusion from other platform operations.

**Accept the shared core** when its tests simulate connection, job completion,
a stale result, reconnect and shutdown without a window or ImGui types.
The existing frontend must still run the same flows through that core.

## 4. Prove one complete egui/eframe screen

Add a separately selectable frontend while retaining the ImGui reference.
Start with the read-only Stats flow. Submit `Job::History`, display the list,
select a match with `Job::Detail` and render participants and ranks. Reuse the
existing detail cache test and shared fixtures.

**Accept the screen** when both frontends produce equivalent history and detail results
on the same fixtures. Verify loading, empty, error, retry and session switch
states, including a late reply from the previous account.

## 5. Migrate the remaining features in increments

Maintain a parity checklist for each slice. Move Launch and Settings, Profile
and Info, builds and runes, Misc and performance restore, then lobby, draft,
Counter, Honor and report review. Finish the remaining Stats actions. Verify
the selected process, account, generation and game before applying actions.
Preserve explicit confirmations, settings compatibility and recovery paths.

Test Unicode text and clipboard round trips, keyboard input, saved window size,
capture exclusion and mixed-DPI monitor changes. Coordinate font selection,
scale changes, cache invalidation, hit testing and renderer recovery.

**Accept each slice** after comparing fixture results side by side and checking
its Windows integrations. Cancelled or stale actions send nothing. Any parity gap
stays visible on the checklist and blocks retirement of the affected path.

## 6. Validate Windows parity and measure performance

Retest launch, disconnect/reconnect, process switching, automation feedback,
backup/restore, resize, minimize/resume and exit. Use synthetic sessions for
mutations. Compare the original and candidate release builds on the same
machine with recorded SHAs, toolchain, renderer, DPI, data and cache state.

Measure repeated cold and warm launches to first usable frame, idle CPU and
working set over equal visible and minimized intervals, and input-to-frame
latency for the same interactions. Use a sustained controlled session for idle
sampling. The capture command exits after a few frames.

**Accept the comparison** when it records actual samples, variation, functional
differences and any trade-offs. Resolve parity blockers before removal. No timing
or memory baseline was measured in Phase 0.

## 7. Retire the old GUI build chain

After parity, remove ImGui bindings and adapters, the custom DX11 bridge and
vendored backend, the ImGui atlas ABI and unused GL fallback dependencies.
Retire `build.rs`, direct `cc` and FreeType/vcpkg setup when no longer needed.
Review the CRT choice independently and update CI and build instructions.

**Accept removal** when a clean Windows checkout builds and passes tests without
the old GUI prerequisites. Inspect `cargo tree --locked --target x86_64-pc-windows-msvc -e normal,build,features`
with the actual release feature flags, plus verbose build logs and the binary's
imports. Document remaining native, build-time, Win32 and unsafe boundaries.
GitHub language percentages cannot establish transitive Rust purity, absence
of unsafe code or performance gains.

## 8. Prepare the release candidate

Update the README, prerequisites, diagnostics, release notes, known limitations
and settings recovery guidance. Build a locked candidate from a known clean
commit. Record its checksum, features, test evidence and rollback procedure.

**Accept the candidate** after testing that exact binary on Windows, including
fresh launch, settings upgrade, a complete screen flow and shutdown. Link it to
its SHA and validation record. Remote merge and release publication each
require a separate later decision.
