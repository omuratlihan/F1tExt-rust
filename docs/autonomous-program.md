# F1tExt for Windows

## Decisions and work board

The owner chose to modernize the production Dear ImGui interface. Keep Rust state
and worker ownership, the native DX11 bridge, static FreeType and the OpenGL
fallback. Replacing all views would require rebuilding and qualifying their input,
rendering, persistence and recovery paths. The separate Stats experiment
at `57a1d98503780daa51474c46947070552bfe58d2` remains on
`feat/f1text-egui-prototype`. Its four tests are outside this program.

| Increment | Acceptance | State and owner |
| --- | --- | --- |
| A. Recovery and isolation | Baseline tests, protected fixtures and a shared lease | Implemented. See the native run record below |
| B–D. Interface and reliability | Real views at minimum size, deterministic state tests and two read-only reviews | Implemented. [Before and after](ux/README.md) with synthetic data |
| E–F. Qualification | Sealed Core, reserved Desktop, archive, independent extraction, reviewed PR | [PR #3](https://github.com/omuratlihan/F1tExt-rust/pull/3) tracks the tested commit and current outcomes |
| Release | Verified private bundle, licensing, real-client policy and compatibility evidence | Owner and release reviewer, [hold public distribution](release-review.md) |

### Windows startup verification · 2026-12-29

The first reserved host run used `942362847c6a2aafb0a820eef1eede5fcd8afcf0`.
Its [hosted Core](https://github.com/omuratlihan/F1tExt-rust/actions/runs/52488751212)
and local Core passed. The independent foreground and input checks admitted
the host at 120 DPI. Counter and its guard group passed. The Preferences
fixture was visible but had no focus in its first three frames. The driver
stopped before sending input to it. The foreground owner at that instant
was not recorded. The interrupted run remains invalid for acceptance.

The next driver distinguished visibility from activation. On
`90eedb8755f8da8d1884da83b3fb45d6bddc4bc4` local Core passed 229 tests
per profile and all 165 tooling checks passed. The EXE matched the
first one byte for byte. During a fresh reservation the original terminal
remained in front for the 1.5-second observation period. No message went
to Preferences. Each attempt stopped in group three after 18 expected
outcomes, including three deliberate rejections. The two interrupted
receipts and their cleanup records are separate from acceptance.

The [attended procedure](local-verification.md#attended-host-reservation)
now supports a Windows handoff to one identified verifier. Only initial
show and deliberate restore permit an activation request. Historic traces
also showed distinct foreground owners for the two minimize commands.
The driver checks each separately. Fourteen additional offline controls
cover these changes. The 179 controls include all 157 original checks.
On `6162073470511fc84d9a91fd5b17706e263ffb0c` the host passed Counter,
guard, regression and pointer groups. The next case stopped at the
identity check immediately after minimization. The combined diagnostic
did not identify the failed predicate. The receipt covers 32 expected
outcomes and one interrupted child. The driver now checks the pinned
native window directly, records the minimized enumeration separately
and rejects thread, handle, process or session replacement. Five more
controls exercise those refusals.

Review of the private recovery images also exposed the local profile
path in preference errors. The new regression failed on the original
message and then passed with the other 12 preference tests. The message
uses the Windows environment variable in place of its expanded value.
The file, save policy and recovery actions are unchanged. Keep earlier
images private and qualify the changed binary separately. PR #3 records
the final run and engineering status.

### First 1.0.0 source checkpoint · 2026-12-29

Resumed the existing draft at `43f0f08a1375ba5a5289087ca3cb0fa1a65dfa9c`,
tree `0f7bdf1e1e1ade2a0b96b9cfce01a3a3db1df253`. The existing 14 receipts
and [hosted run](https://github.com/omuratlihan/F1tExt-rust/actions/runs/51783872812)
were checked against that revision. The 229 Rust tests per profile,
139 tooling controls and 81 renderer pairs form its baseline only.
The draft [PR verification table](https://github.com/omuratlihan/F1tExt-rust/pull/3)
tracks the resulting head, tree, local executable and actual run outcomes.

- The source version is now 1.0.0. The dependency versions are unchanged.
  Cargo supplies Settings, Windows version information and the isolated
  `--version` query. Core and package checks compare Windows metadata and
  CLI output with Cargo. The synthetic Settings view shows the same value.
  [Changelog](../CHANGELOG.md)
- Readiness exited 2 because an independent reservation was missing.
  No host input or interactive launch occurred. The
  [attended command](local-verification.md#attended-host-reservation)
  lets the session owner reserve one test window after arranging exclusivity.
  Host records bind the initial HWND and the exact input sample. The verifier
  retains its machine-wide mutex, separate lease and per-action checks.
- The verifier checks all child launches immediately before process start.
  Window evidence now ties the intended mode and sole renderer line to the
  scenario. It rechecks the worker counts and idle intervals on import.
  A temporary test opened its file using the wrong PowerShell constructor
  overload. Passing the explicit delete-on-close enum reproduced the helper
  lifetime and fixed the test.
- Keep PR #3 in draft pending a qualified native run and review. The next
  operator step is the independent reservation. The driver expects 17
  groups, 69 children (13 deliberate rejections) and 211 images. Keep
  simulated scaling separate from physical monitor results.

Engineering integration requires native acceptance, clean and reviewed
source, matching verification evidence and current repository rules.
Verify the resulting main tree independently. The owner manages external
approvals, live qualification, tags, installers and releases separately.

### Previous checkpoint · 2026-12-25

The continuation resumed the existing PR. Both the feature and manual CI
branch were at `b916a574150c12707c2e1bd0aef8d4b5d7681ec9`, tree
`1810adcdb53ae86e8c98b01d8909e8b7b2a8f518`. Rechecked the original
receipt seals, 86 build inputs, 215 debug and 215 release tests, 85 tooling
controls, [hosted attempt 1](https://github.com/omuratlihan/F1tExt-rust/actions/runs/51761971712),
81 identical synthetic renderer pairs and the private extraction. Those
results apply only to that revision. The local EXE SHA-256 was
`4D7FBDA34D6BF743AF4C347171E570F17667F9A718B112A9D5962FCC4B3D6CE2`.

| New checkpoint | Change and measured development checks |
| --- | --- |
| `71ae4257ff225b25efcf1e67a280df333cf40024`, tree `c4c5fc8b5a223dc64ae7609b0a49ec152bb5ac1c` | Restrict draft identities and team lookups, expire stale results, explain account actions and reject unknown arguments. Restore compact Stats fixture targets. Development debug tests passed 224, all 215 previous names retained. Strict Clippy exited 0. [Updated synthetic previews](ux/README.md#reproduction). |
| `0623fa8cfa2f67474ce95af737fcb2b7ae14cae2`, tree `3c2aa42111cf3ea8f9405249d50081f6c8eee72c` | Strengthen desktop checks, add Stats delivery and trace-bound process measurements, verify source inputs and Rust notices, order compiler path mappings by specificity. Development tooling passed 128 including the original 85. All 95 CI simulations and the workflow validator exited 0. Optional ShellCheck and pyflakes were unavailable. |
| `bdcbd71fd5c5c4a275c74b5e0c45fb6250413f64`, tree `4da283fc9f1f409335f05f50de0cbdb889bc6e06` | Recorded the [feature review](release-review.md). Clean local Core exited 0 with 224 tests per profile. The diagnostics simulation initially rejected a local toolchain override. With that override absent, the full wrapper exited 0 including all 24 diagnostics. The initial source ZIP failed independent offline rebuilding and was rejected. |
| `a14a6a21e5b394a294eed131ae3a217cbddaf259`, tree `fbd0d7cf96ce0a8781d6dbe6899a189e6c4df481` | Included resolution-only dependencies and verified reproducible links. Local Core passed 224 tests per profile. All 135 tooling controls, 95 CI simulations, the validator, 1 positive and 39 negative workflow cases and 24 diagnostic probes passed. Private source staging and an independent offline rebuild exited 0. |
| `f112ff65d19ee3fb0e9d33f55782918b6614d5c9`, tree `de91d8dc05f40dd48c0b4d13ef68f66eb190d7c5` | Fixed import and minimap outcomes. Local Core passed 228 tests per profile. Tooling and workflow controls passed. All 81 synthetic renderer pairs matched. The private ZIP rehearsal and offline rebuild passed. Superseded after review of ready-check attribution. |
| `add3467758213ba0aaffd177fe16920526dca26e`, tree `af14fb663a5b2bdc976bb9595a913bbbbea5a118` | Fixed ready-check attribution. Local and [hosted Core attempt 1](https://github.com/omuratlihan/F1tExt-rust/actions/runs/51781154031) each passed 229 tests per profile and 135 tooling controls. All 81 synthetic renderer pairs matched. The source rebuild matched the local EXE. The private package passed extraction but omitted embedded credits. Withhold this package. |

The first source archive had all 126 compiler inputs. Cargo still needed
`getrandom` and `jobserver` during resolution. The build exited 101 on the
first missing archive. Adding both verified inputs in a separate diagnostic
build reproduced the machine code, with differences in four timestamp
fields and the CodeView identifier. Source staging now validates the full
locked Windows graph. Core requests reproducible linking, verifies the
PE marker and hashes the scanned bytes. Two isolated test links were
identical. A development suite invalidated by a simultaneous policy-pin
edit was retained. The next 135-control attempt passed. At `a14a6a2` a
fresh target built from 94 extracted project files and 128 locked archives,
using sealed registry metadata, the same tools and the existing verified
native install. Both EXEs had SHA-256
`64254EBA63C694B791EF36DFCC966635AB18AEA8562D02254C4E881C31404B8B`.
This check does not establish redistribution rights or a standalone build.

The final review exposed two misleading settings results. Backup import
could claim both writes took effect or that the second failed after a
lost response. It now distinguishes the two acknowledgements, preserves
uncertainty and stops on the first error. Minimap changes and imports
invalidate the old scale until the next reading. Four regression tests
exercise malformed files, exact write counts, rejection, transport loss,
readback and disconnects. After an import is queued, Launch and Settings
retain a generic reminder until dismissal, including across session changes
in the same process. It carries no player or response data. The policy
review distinguishes reading Honor completion from submitting a vote. Use the
[draft PR](https://github.com/omuratlihan/F1tExt-rust/pull/3) for the
resulting head, executable and current qualification results.

Reviewers also checked the draft, lease and source fixes. Explicit visibility must
precede cache use. A failed phase read must also clear stale names.
Reservation checks now bracket process enumeration. Stats case, renderer,
ordered results, timing intervals and process samples are checked together.
Source review reads notices from Git, scans decoded manifest data and
checks the Rust revision. A private offline build from an empty vcpkg tree
verified 30 native build records. A separate locked Cargo home and release
link check passed. These are prerequisite checks. Use the PR evidence for
the exact final commit, clean Core, local executable, packaging and hosted
job. Keep the raw receipts and dependency homes private.

Review found that manual acceptance could make a rejected or unsent
automatic request appear successful. Two offline regression cases failed
on the previous implementation. Game now shows the observed acceptance
separately from the original request result. Repeating the observation
produces no duplicate update or extra request. The ready-check delay,
one-attempt guard, reconnect handling and decline behavior are unchanged.
The updated debug suite passed 229 tests, including all 215 from the
handoff. Both reviewers inspected the corrected synthetic view.

At `add3467` the local executable and independent offline rebuild had
SHA-256 `D802D85222891A9EDCB4AE402DEE9FDF16D8A92781A69A69540AC1CE2A9A5639`.
The hosted input manifest matched the local files normalized to CRLF.
Hosted MSVC ended in `37032.0` and local MSVC in `37029.0`. The two
executable hashes differed. Only the sealed local EXE was rendered.

Review of dependency archives found that scanning named license files
missed credits in headers and source comments. The embedded fallback font
and both character tables matched bytes in the executable. Package
verification and source staging now check a separate [notice](../native/imgui/NOTICE.txt)
against the reviewed binding and Core input. The original GPL and ImGui
licenses remain unchanged. See the [release review](release-review.md)
for open data rights and the draft PR for the exact resulting candidate.

The owner authorized native testing subject to independent isolation.
No qualifying guest or independent host reservation was available at
preflight. No interactive fixture or input was attempted. A quiet input
sample cannot establish exclusive access. The next desktop action is
[read-only readiness](local-verification.md#desktop-coordination) after
the coordinator verifies the test session. Keep physical DPI, recording,
foreground interaction, visible idle and restore performance open.
Keep the native gate for source integration. Retain the
[policy and distribution gates](release-review.md) for the owner before publication.

## Starting point, 2026-12-25

The public origin had two merged PRs, no open PR or Phase 4B branch, one
manual workflow and only the historical tag `v0.1.0`. PR #2 put main at
`e56c0d23829633e23895e1f68271a95ce1d37f29`. The dedicated
`feat/f1text-imgui-ux` worktree starts at its Phase 3B descendant
`b5c443b8df90cf21e5c4089946949d8fc6cf399c` (tree
`70344b1089e9522914f1f110810c4046676e7766`). This includes the
`bec5f71` history isolation change. The prototype and CI registration
worktrees were clean and left alone. Retain the CI branches, including
`ci/f1text-hosted-core`, the workflow's only allowed dispatch ref.
[Hosted run 50584899425](https://github.com/omuratlihan/F1tExt-rust/actions/runs/50584899425)
succeeded on `d4fd9133d0d3c68f72acb568a78b0e2ec1d37c5a` only.

The Phase 3B build input digest matched [the recorded local baseline](phase3b-stats-history-presentation.md).
A fresh isolated `cargo test --offline --locked` exited 0, 172 passed.
Windows x64, Rust/Cargo 1.100.1 via the verified stable alias, PowerShell
7.6.11, cl 19.52.37029.0, SDK 10.0.26100.0, static FreeType 2.15.0,
imgui 0.12.0, winit 0.30.13 and glutin 0.32.3. No new dependencies.

## Workflow audit

Direct code evidence at the starting tree. The minimum is 765 × 500 logical
pixels. All tabs share outer scrolling. Existing native evidence predates the
redesign. Tests below describe coverage in the repository, not a new Desktop run.

| View and input | Output, risks and recovery | Baseline constraints and coverage |
| --- | --- | --- |
| Launch and connection, client path | Launch or wait for identity and patch. Starting a process needs deliberate input. | `ui::View::draw` shows an empty name while loading and uses a dash for patch state. Identity, patch and worker tests. |
| Stats, Me and player lookup | Load ranked, restrictions, mastery, recent games, detail, shared matches or inspect by ID. Social buttons send requests. | `stats_page` combines several scrolling tables. Loading disables the page. History and detail have separate generation-bound failure states. Worker tests and a synthetic history driver. |
| Game and postgame | Queue, positions, invitations, lobby, ready check, honor and return. Separate configuration, acknowledgements, observations and unknown writes. | Dense columns, status strings and conditional buttons in `game`. Scripted transport, lost replies and terminal-empty Honor tests. |
| Draft and Counter | Select champions, ban, swap, message, scout, dodge, review reports and inspect suggestions. Role, availability, patch and identity gate results. | Search combos, countdown, retry and provider errors compete for room. Draft, automation, Counter and report tests. |
| Private games | Create a room or add an eligible bot to a team. Missing, stale or invalid difficulty metadata must block writes. | Compact selector and status in `BotSelection`. Bot fixtures check POST counts and lobby changes. |
| Profile and saved builds | Edit profile values, search rune pages and item sets, review deletion. Some changes directly affect the account. | Three dense columns and long lists. Controls, builds and transport tests. |
| Miscellaneous tools | Select client, apply or restore performance settings, manage friends, loot, purchases, name and support. | Destructive actions have confirmations. Background client scans must stay passive. Performance, controls and idle tests. |
| Settings and close | Change local settings, request Windows capture exclusion, manage backups and recover failed writes. | `capture_setting` separates desired and observed states. Fixed dialog buttons, pending save and error text need room. Capture, malformed preferences, delayed save and exit decision tests. |

## Safety and evidence

Use [the local verification procedure](local-verification.md). No dedicated
guest, working Sandbox or cooperative desktop reservation was established.
Interactive HOST NATIVE, GUEST NATIVE and SANDBOX are deferred. No game, real
account, input driver or screen capture on the shared desktop is authorized
by an idle clock. Keep raw receipts, tool paths and identity evidence private.

Open risks include actual capture exclusion, native DPI transitions, real
client compatibility, ambiguous Honor responses and distribution clearance.
Only independently reviewed, qualified work is eligible for integration.

## Engineering log

### A. Shared desktop and offscreen baseline

Starting at `b5c443b`, the old layout command unconditionally showed its
window. The new command builds only a disabled, hidden, nonactivating target
and reads its own render buffer. WGL could not make a context current on a
separate non-input desktop during development. Bypassing winit's platform
and cursor setup for captures fixed this without interactive input. The first
debug preview also caught a null empty-vector slice in imgui 0.12. Fonts now
prepare once before choosing DX11 or GL. A fresh atlas regression covers it.

Both reviewers identified unguarded launches and reservation gaps. The
interactive verifier now binds a single reservation snapshot, checks ownership
at action boundaries, keeps a crash marker, and closes the original lease by
handle. Invalidated runs cannot qualify. The test suite uses private mutexes
and synthetic input timestamps. No cross-project coordination was assumed.

Development checks exited 0 for `cargo test --locked --offline` (174 including all
172 original names), `scripts/test-verification.ps1` (46 including all 36 original
controls), `tools/ci/test-hosted.ps1` (95 simulations) and `tools/ci/verify-draft.ps1`
(local policy and pinned actionlint). OFFSCREEN/SYNTHETIC previews of Stats, Game,
Draft and report review matched between DX11 and OpenGL at 765 × 560. Inspected
all four. The Stats PPM hash matched the previous `7F81FBEA…` reference.
Checkpoint `ce7ea5b56d754c2d0984e302b3abf7eb08b5bb57`, tree
`57729013536db0d33c8cb60d923767075a48d014`.

### B. Navigation, Stats and Settings

Started from the A checkpoint. Segoe UI is loaded from Windows with a bundled
ImGui fallback. The changed font and size invalidate old caches. Use Ctrl plus
the visible tab number when outside a text edit. Tabs and the capture warning
stay visible while the page scrolls. The header distinguishes waiting for a
client, waiting for a player, patch progress, pending writes and saved settings.

Stats keeps the worker and its receipt checks. Refresh, empty results, failed
reads and retry now have separate presentations. A new detail preview exposed
an invalid empty slice in imgui 0.12's unsorted table binding. The UI now checks
the count before copying one sort key. Another empty-list failure occurred on
OpenGL while measuring the first save dialog frame. A cleared frame now needs
no draw-list iteration. The two development failures remain in private receipts.
After repairs, the five 765 × 560 OFFSCREEN/SYNTHETIC frames for Stats, detail,
Settings, uncertain capture and save recovery matched across both renderers.
Inspected the pixels before changing the reference to `C336C5CD…`. Also inspected
765 × 500 logical layouts at simulated 100% and 125%.

Review A required worker admission errors, local notices and binding backup
imports to the confirmed player through dispatch. Review B required revalidated
installation targets, safe editing and close, fixed capture warnings and updated
fixture coordinates. Both rechecked the fixes. Tests drive only a private ImGui
context and a synthetic bot service. This does not qualify native interaction.
Development `cargo test --locked --offline` exited 0 with 188 tests, including all
172 baseline names. `cargo clippy --all-targets --locked --offline -- -D warnings`
exited 0. Retain the independent full Core and reserved Desktop gates.
Checkpoint `d9eb3bd8120f62d73f6921c592e886f881a7b171`, tree
`67dc72db03a42020fef42cf213484263e0878153`.

### C. Game, account and client controls

Started from B. `ui/play.rs` groups the lobby, Draft and postgame panels and
selects the relevant one on a phase change. Builds and runes remain available
in each. `ui/account.rs` separates a typed query from its previous result.
`ui/tools.rs` requires a chosen friend folder and identifies missing clients.
Legacy launch, account, deletion and Dodge confirmations default to Cancel.
Client acknowledgements, verified state and uncertain outcomes are distinct.
The bot service test now expects “Add bot request acknowledged” on HTTP success
because the POST supplies no independent roster readback. Its request count,
timeout assertions and the separate Desktop fixture contract are unchanged.

The reviewers found empty-owner and stale draft confirmations, pending launches,
refund account identity, ambiguous deletes, a stopped worker and a misleading
empty roster. Both rechecked the repairs. Every account-bound foreground command now checks
its owner again at dispatch. A lost or denied Dodge result stops further writes.
The legacy fallback still supports missing routes and a revalidated, still-open
room after acknowledgement. Bulk deletes retain uncertain outcomes. The store
must return the login account ID, which differs from a summoner ID. Missing
ownership or purchase metadata blocks the refund. Live compatibility remains
unverified. No automatic gameplay feature, repeat count or timer was added.

OFFSCREEN/SYNTHETIC development checks included DX11 at 765 × 500 and OpenGL
at 1148 × 750 (simulated 150%). Inspected the affected pages, including
the corrected empty roster and report modal. UNIT-ONLY tests send events to
an isolated ImGui context. No client, desktop or OS input was used. Development
`cargo test --locked --offline` exited 0 with 206 tests including all 172
baseline names. Strict all-target Clippy exited 0. Refresh and verify the
sealed build before making packaging or performance claims.
Checkpoint `1c28306f2ac354f473adfa09b8f1f7fa96446262`, tree
`f669170c002ce038c01acea2e01f701e0b740bb7`.

### D. DPI, reliability and build privacy

Started from C. The 200% fixture showed soft text. Render common Latin
glyphs at twice the density in the existing atlas and keep the rest at their
original resolution. Verify metrics across a cache round trip, reject corrupt
data and never truncate a pre-existing temporary file. On this Windows image
the code point sets matched exactly, with 52,514 distinct glyphs each.
The cache grew from 11,791,764 to 11,853,204 bytes. Thirteen DX11 and OpenGL
OFFSCREEN/SYNTHETIC pairs at 765 × 560 matched byte for byte. The inspected
Stats frame now has PPM SHA-256
`6FC8FA1451068FDAB76A7AE89BC3AAA8ACEDFFBEF36B6B9356EDCA8DCF370146`.
The independent desktop comparison remains required.

The historical executable contained build paths. Core remaps the compiler
roots, uses a filename for PDB references and preserves native assertions
with a public component name. The old binary tripped the scan. A development
release probe passed. Review prompted exact compiler mapping checks and
independent rejection of solid frames, private package text and escaped JSON
paths. Detection uses invariant casing on localized systems. Only a sealed
Core run can establish the result for a particular candidate.

Development `cargo test --locked --offline` exited 0 with 209 tests, 37 new
since Phase 3B. Strict all-target Clippy exited 0 after fixing an initial
test-only lint. The new `scripts/verify-offscreen.ps1` consumes a clean Core
receipt. It checks two renderers at four simulated scales and records process
samples. The synthetic timing excludes presentation and cannot measure human
response, interactive idle or real monitor transitions. Keep those native
checks pending until a dedicated guest or verified reservation is available.
PowerShell tooling (74 controls), CI simulations (95 controls) and the
pinned workflow validator exited 0. Neither set of controls dispatches CI.
Checkpoint `5f1b9935de2552d358e3c66b605f1c4fdf9b3b26`, tree
`f723b0ff25a61196bb79dbbe90cee0c281811e89`.

### E. Verification and private staging

Started from D. [The reviewed changes](https://github.com/omuratlihan/F1tExt-rust/pull/3/commits)
and the PR identify the candidate. Record `git show -s --format="%H %T" HEAD`
with the receipts after committing. Any subsequent change of HEAD requires
a fresh verification decision. Exact results belong with the tested commit.

Updated the [application guide](../README.md), reviewed synthetic screenshots
and [local procedure](local-verification.md). A distribution rehearsal now
repeats the ZIP build, checks the contents before extraction, then runs the
extracted binary on both hidden renderers. It cannot qualify a package.
The normal package still requires Desktop and manual image review.
Component inventory uses compiled Cargo inputs including build tools,
matching local crate checksums and five native package notices. The
development probe read 126 crates and 216 notice entries.

An early test revealed a retained file handle on invalid compiler logs.
The reader now hashes and parses the same closed-file snapshot. Both
reviewers checked this fix and the final Core and ZIP seal checks.
`scripts/test-verification.ps1` exited 0 with 83 controls, including
all prior names. `tools/ci/test-hosted.ps1` exited 0 with 95 simulations.
`tools/ci/verify-draft.ps1` and pinned actionlint exited 0. These are local
checks. The workflow uses PowerShell. ShellCheck and pyflakes were absent.
Verification checkpoint `7af7c90602c8244751c54f4db7018374f448f155`, tree
`a72c4b2e8c1144b60ac917d57201be20d9e12561`. The following documentation commit carries the
screenshots and release notes.

### F. Integration and release decision

The first full run used `da6a8f85656c0997c6337e6ef883dc18b09a6935`,
tree `1db0443bc37788466d9bec3735ce5494b7433041`. Local Core exited 0
with 209 debug and 209 release tests. The tooling and CI simulations exited
0. OFFSCREEN/SYNTHETIC exited **1**. All 136 children completed, but 12
of 68 DX11 and GL pairs differed at 125% and 150%. That binary was rejected.

Clip coordinates explained the mismatch. DX11 truncated each edge while GL
converted the origin and extents independently. DX11 now uses the same
conversion and gets the actual target height on creation and resize.
The 12 failing pairs matched on targeted repeats. A 901-pixel rounding case
is checked at compile time. Eight more pairs at simulated 175% matched in
development. The [expanded matrix](local-verification.md#offscreen-rendering)
requires exact equality on all 81 pairs.

Review of the frames also led to numbered match retries and a deletion
review listing individual targets, including entries hidden by search.
Both reviewers checked the changes. Revalidate raw IDs, titles and page
permissions, clear stale selections and keep imported-page prefix rules
visible. The scripted checks reject conflicting entries before a write.
In a private ImGui context Escape, switching accounts and renaming a page
invalidated the confirmation. A test initially assumed Enter activated
buttons. With keyboard navigation active, Enter leaves the dialog open
and Space activates the default Cancel button.

Code checkpoint `b6c312f191fb0314abbac3c4dd0bd5afee6d2609`, tree
`ede56c429d20d1b11608faf909e0259364813288`. Development debug tests
exited 0 with 215 passing, including the 172 baseline names. Strict Clippy,
85 tooling controls, 95 hosted policy simulations and the pinned workflow
validator exited 0. The last documentation commit records the reviewed
preview images. Use the [review history](https://github.com/omuratlihan/F1tExt-rust/pull/3/commits)
and the PR for the corresponding full-source receipts. Keep these
development results separate from the final clean-source verification.

### Remaining gates

1. Engineering compares the PR head against the [Core, hidden render,
   rehearsal and source review](local-verification.md) receipts. Rerun
   on any new candidate. Check the first-attempt hosted status separately.
2. The test coordinator arranges an isolated Windows session with both
   graphics backends. Check interaction, focus, native scaling, failure
   recovery, CPU and memory at idle, minimization, restore and input timing.
   Invalidated attempts must be retained. Do not reuse the old native result.
3. The owner verifies [Riot product registration](https://developer.riotgames.com/policies/general),
   [game integrity](https://support.riotgames.com/en-us/riot/events/third-party-applications),
   endpoint use and any necessary policy changes before separately authorized
   live qualification. Review the source offer, dependency notices and
   [unreleased changes](unreleased.md) before considering distribution.
4. The maintainer checks repository rules, resolves review and merges only
   qualified changes. Preserve other branches and the prototype. Recheck
   the resulting main SHA, build inputs, Desktop and package. Withhold public
   releases while mandatory gates are open.
