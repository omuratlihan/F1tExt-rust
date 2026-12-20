# Phase 1 verification matrix

**Phase 1 closed for local Windows and offline acceptance on December 19, 2026. Local PASS. Hosted CI DEFERRED. Public release unqualified.**

This matrix covers the local Windows build and offline behavior. The [integrated audit](phase1.8-integrated-reliability-audit.md) records the decision, failures and evidence. The Phase 1.8 baseline is **157 tests**, including the 153 from Phase 1.7B. An offline pass does not establish live interoperability, recording protection or release readiness.

**Local verification and scoped publication.** [Phase 2C](phase2c-github-sync-preflight.md) synchronized the integration branch. The owner subsequently authorized normal pushes of verified development work within an explicit branch and review scope. Keep acceptance local. Preserve all required checks. Hosted CI stays **DEFERRED**. The earlier January 1, 2027 allowance date grants no authority to run jobs, buy capacity, open or update a PR, merge or release.

## Historical results and current coverage

Counts are cumulative suite sizes at the named milestones. See the linked reports for the original scope, exceptions and preserved failures.

| Milestone | Tests | Evidence and boundary |
| --- | ---: | --- |
| [0](phase0-baseline.md) | 79 | Windows release tests, build and Stats capture passed. Strict Clippy found ten diagnostics. |
| [0.1](phase0.1-clippy-cleanup.md) | 79 | Both profiles and clean lint, repeat Stats capture. |
| [1.1](phase1.1-preferences-exit.md) | 83 | Real file failures on synthetic preferences. Retry, Cancel, Escape and discard. |
| [1.2](phase1.2-patch-metadata-recovery.md) | 90 | Separate player and patch state. Bounded retries and session checks with simulated replies. |
| [1.3](phase1.3-automation-error-recovery.md) | 104 | Nine rendered offline outcomes and mock write guards. Acknowledgement alone cannot demonstrate server effect. |
| [1.4](phase1.4-bot-difficulty-validation.md) | 114 | Catalog and lobby ownership. Exact supported level, simulated dispatch. |
| [1.5](phase1.5-capture-exclusion-state.md) | 123 | Five simulated setter/readback cases. The earlier read-only observation concerned an untouched window. |
| [1.6](phase1.6-honor-postgame-protocol-review.md) | 139 | Offline review completed. Incomplete ballots, stale owners, unknown outcomes and recipient guards. Terminal empty remains unresolved. |
| [1.7A](phase1.7a-window-performance-dpi.md) | 143 | Redraw scheduling, worker deadlines, invalid surfaces and logical coordinates. Native 125% and simulated scales on two renderers. Preserve the failed intermediate release run. |
| [1.7B](phase1.7b-counter-identity-compatibility.md) | 153 | Pinned 173-pair review, two historical public page contexts and simulated Counter responses. No live coverage expansion in 1.8. |
| [1.8](phase1.8-integrated-reliability-audit.md) | 157 | Exclusive test directories, contention and temporary-file obstruction, fixture focus replay and integrated Windows repeatability. |

## How to treat gaps

A reproducible integrity, security, incorrect association or input defect in scope, a failed mandatory check or a missing review blocks local closure. Historical uncertainty alone can remain open after adequate repeats and independent review. A release gate below blocks the named public claim or distribution decision until the owner obtains the evidence or explicitly limits supported scope. A limitation describes an unsupported guarantee that must not be advertised. The milestones below are recommendations only.

| Question and classification | Current evidence | Prerequisite, safe method and pass criterion | Suggested owner and point |
| --- | --- | --- | --- |
| Backup intermittency, residual | Two original symptoms, no historical directory IDs. Equal candidates reproduced interference. Current isolated Windows parallel and serialized checks cover the fix. | On any recurrence retain test ID, opaque root ID, create error, lock stage and cleanup order under private synthetic roots. Require distinct owners, unchanged foreign bytes and no leaked directories or unexpected mock request. Exercise separate processes before claiming cross-process resilience. | Test maintainer, Phase 2 and release gate for any recurrence |
| Escape and missed DPI interactions, residual | Old images lack event history. See the 1.8 receipts, startup replay diagnosis, failed pilots and displaced release. | Keep visible, PID-bound, ordered input on a dedicated interactive desktop. Match active down, release point, edit, modal, file and later rendered checkbox. Stop on conflicting input. A delivered wrong transition blocks acceptance. | Windows QA, Phase 2 |
| OpenGL offscreen pixels, residual | PrintWindow reads the client, including rows outside the monitor. Historical retained rows and clean reveal have separate meanings. | Record bounds and origin, presentation timing, capture after Cancel and reveal. Require visible rows and controls to match the expected unshaded state. If corruption is visible, compare compositor and renderer output on expendable synthetic content before attributing ownership. | Graphics QA, before renderer parity |
| Terminal-empty Honor, unresolved protocol | An active game can have a temporarily empty ballot. Waiting can last until gameflow changes. No terminal timeout. | Obtain an authoritative versioned ordering rule or separately consented, redacted read-only sequences with game ID, pool, eligibility, completion and phase. Include late population and genuinely terminal cases. Require an unambiguous distinction with no early return or duplicate vote before changing policy. Never issue a vote for this check. | Protocol owner, gate for changing Auto lobby semantics |
| Other protocol identities, restarts and exactly-once execution, limitation | Per-session mock guards, bounded histories, revalidation before dispatch and suppression after ambiguous effects. A server can change after the final read. | Exercise ambiguous IDs, response loss and restarts against a disposable simulator. Require abstention on weak evidence and no replay inside the supported lifetime. A stronger guarantee would require durable server identity and idempotency evidence. No real writes. | Protocol owner, before stronger guarantees |
| Live League and provider compatibility, release gate | Versioned contracts, simulated LCU and Counter fixtures. Unreviewed champions remain unavailable. | Require separate authorization and an approved version, redacted read-only traces, service rules and matching game metadata. Reconcile numeric IDs, aliases, lanes, patch and returned context against published inputs. Reject ambiguity. Never send credentials to a public provider or bulk probe it. | Integration owner, before advertising live support |
| Capture setting and effectiveness, unsupported claim | Requested state, simulated acceptance, rejection and missing readback. No native setter or recording test. | Only with separate approval on non-sensitive disposable windows and supported OS builds, compare request with readback and independently observe permitted recording modes. Report failures and limits per environment. Make no blanket promise and add no evasion capability. | Windows and privacy reviewers, before any protection claim |
| Native monitor transitions and older Windows, release gate | One Windows 11 host at 120 DPI. Simulated 100/125/150/200% and real resizes cannot establish native transitions. | Specify minimum supported builds. Use preconfigured machines and two physical monitors of different DPI, move back and forth on each backend. Require stable layout, pointer hits, restore, saved size, text and modal visibility without changing global settings. | Windows QA, release matrix |
| Handle recycling and automatic fallback, untested | Handle invalidation and explicit backends exercised. Neither actual reuse nor automatic fallback established. | Use isolated window creation/destruction, observe real reuse if it occurs and check stale state never transfers. In a disposable failure environment observe DX11 initialization failure, cleanup and automatic OpenGL selection or explicit safe failure. Require correct input, render, shutdown and no stale capture state. | Graphics owner, before fallback claims |
| High-DPI text and old preferences, limitation | A fixed atlas can soften enlarged glyphs. Legacy physical sizes interpreted as logical can enlarge the restored window. | Compare synthetic legacy sizes and new saves on small and high-DPI screens. Require reachable controls, legible text and stable subsequent save/reload. Record any clipping as a parity issue. No font or preference redesign here. | UI owner, parity review |

## Phase 2 handoff and repeat criteria

**Phase 2A handoff.** Core, all 16 local Desktop groups and independent
candidate extraction with offline smoke passed on the same executable.
The interrupted first attempt remains separately recorded. The reusable command is
`pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Core`.
Use the [operating instructions](local-verification.md) for the separate
tooling controls and reserved interactive Desktop run on the same Core ID.
The [local record](phase2a-local-verification-artifacts.md) covers the scope
of the candidate. A headless run cannot satisfy Desktop or the extraction
smoke check. Hosted CI remains DEFERRED until explicit owner reauthorization,
including after January 1, 2027. No replacement cloud CI, hosted or self-hosted
Actions runners, release publication, paid capacity or check bypass.
The original remote-write hold has since been revised as described above.

**[Phase 2B](phase2b-local-ci-draft.md) passed local static review.**
The [manual Core/tooling draft](ci/local-draft-contract.md) remains inactive.
No new Rust or Desktop result. A future trial requires owner approval of
the exact revisions, compatible MSVC/SDK/shell and fresh native evidence.
Hosted Desktop is outside the job. Public release and path/privacy review
remain UNQUALIFIED.

**[Phase 2C](phase2c-github-sync-preflight.md) synchronized the integration
branch and completed CI preflight.** Both reviewers cleared the
branch-only push. Git and GitHub confirmed the integration tip at
`2fb3d5e3ed0041ac082edbdf0bcccb63f945b2f4`. The default branch did not move.
The Cursor check suite remained queued with zero individual checks.
GitHub listed no Actions runs at the last observation.
Hosted native bootstrap and Desktop were NOT RUN. Hosted Core remains DEFERRED.
The existing Core, Desktop and package results belong only to their original
inputs and executable. Public release remains UNQUALIFIED.

**[Phase 3](phase3-shared-core-stats-worker.md) passed locally for Stats coordination.**
Core passed 157 original and eight additional tests in each profile. The
worker drives multiple screens and shares the final exit flag. All 16 Desktop
groups passed on the sealed Core executable. Supplemental DX11 and OpenGL
runs exercised native Stats loading, timeout, retry and rejection of delayed
results across reconnects. The Phase 2A package remains historical.

**[Phase 2D](phase2d-windows-core-ci.md) prepares manual Windows Core.**
The [workflow contract](ci/local-draft-contract.md) covers exact toolchain
selection, fresh native inputs, dispatch identity and offline verification.
Check workflow policy and controlled failures when changing these paths.
The first hosted bootstrap failed and Core was skipped. On changes to the
[preparation boundary](phase2d.1-bootstrap-diagnostics.md), verify real child
status, redaction, failure containment and sealed receipt import. Preserve
the Phase 3 Desktop evidence only for its original binary.

[Phase 2D.3](phase2d.3-hosted-msvc-compatibility.md) follows the second
hosted failure at the compiler and linker version check. On toolchain
changes, test both exact pairs, mixed versions, ambiguous paths, incomplete
SDKs, runner and operator guards, native provenance and receipt import in
the Core child. Run local Core with the local pair. A simulated hosted pair
cannot qualify a runner, its SDK, a native build or Desktop.

The longer reliability repeats below are for relevant changes.

1. Start with a clean local Windows x64 MSVC checkout. Pin the approved Rust toolchain, MSVC, SDK, vcpkg revision, static FreeType triplet and CRT flag. Check lockfile and source manifests before and after the build. Use approved cached dependencies offline. Reject lock drift or changed graphics inputs without review.
2. Run formatting, all-target strict Clippy with warnings denied, locked parallel tests in both profiles and the locked release build. Compare complete names, bodies and results against the accepted baseline. Investigate any removed or changed assertion. Repeat three times per profile and retain the focused ten-plus-one backup gate for reliability changes. A serialized diagnostic cannot replace parallel passes.
3. Use per-run scratch roots, exclusive fixture ownership, finite mocks, no real preferences, endpoints, accounts or native capture setting. Include CLI rejection and failure controls. Treat unexpected requests, stale results, missing receipts, leaked state and silent skipped checks as failures.
4. Separate headless checks from exclusive desktop validation. Reserve an idle interactive session with known DPI and work area for both renderers, all default drivers, receipt-based input, visible-region review and invalid-surface sampling. Mark missing hardware coverage pending. Do not turn absence of a desktop into a GUI pass. Keep attempts and invalidations.
5. Record exact commands, tool versions, exit codes, timing and raw counters. Minimize and redact evidence. Keep private paths, secrets and account data out of exports. Bind the tested executable and every reviewed source to hashes, verify the manifest and test the same artifact used for release decisions. A digest establishes identity only.
6. A later hosted decision requires explicit owner authorization and success for the exact reviewed revision under all applicable required checks. Preserve failed runs and separately report local and hosted status. A reproducible local build alone cannot satisfy a hosted gate.

For the next read-only Stats slice, see [the shared core boundary](rust-migration-roadmap.md#3-separate-the-smallest-shared-core). Preserve the offline regression baseline and review test inventory changes explicitly.
