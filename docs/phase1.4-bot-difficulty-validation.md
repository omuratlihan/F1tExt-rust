# Phase 1.4 · Private-room bot difficulty validation

## Starting point

The local checkpoint `92fde186002706ab1af645585d83d87442123328` on
`fix/f1text-automation-feedback` has parent
`d1801aea5c88c290bfec6a8c01e264c3c970ecce`. Its ten paths are
`src/{automation,automation_fixture,champ_select,lcu,main,ready,stats,ui}.rs`,
`docs/phase1.3-automation-error-recovery.md` and `docs/rust-migration-roadmap.md`.
The index was empty before staging. The staged tree passed the whitespace
check and matched the commit. Development continued on
`fix/f1text-bot-difficulty`.

All 33 Phase 1.3 inputs and the executable matched the recorded SHA-256
values. The two final logs contained all 90 previous test names plus 14
new ones. Comparing the 90 bodies against the parent found exactly two
changes. The hover test still checks two exact PATCHes and the game and
source, and now expects acknowledgement in both modes. The bench test
requires one exact POST, an unknown outcome for 409 and cancellation on
game change. The name-lookup cooldown, active own pick/ban and bench/swap
timer tests matched the parent bodies. The prior report and logs cover
that checkpoint, including its nine automation cases and isolated GUI runs.

## Defect and evidence

At the checkpoint, `src/private_room.rs:33–71` used the union of seven
global choices and the bot's strings. JSON indexing followed by array
flattening collapsed absent, null, wrong-type and empty fields. Filtering
also dropped non-strings. `src/ui.rs:267–313` displayed the entire global
list and reset its index to zero on a bot change. It resolved the selected
bot before processing that frame's click. `src/stats.rs:845–865` trusted
the cached union, including on a later lobby, and could retain old data
after a failed load. `Room::bot` checked a lobby name but did not validate
the pair. The separate smoke routine chose from a narrower advertised
subset and reached the same POST. It creates and closes a real room and
was never run.

The app reads `GET /lol-lobby/v2/lobby/custom/available-bots` as an array
of bot records. Its POST to `/lol-lobby/v1/lobby/custom/bots` sends
`championId` as a number, `botDifficulty` as an exact string, `teamId`
as `"100"` or `"200"`, `position` as `"MIDDLE"` and an empty `botUuid`.
[Riot's League Client API note](https://developer.riotgames.com/docs/lol#league-client-api)
does not guarantee third-party protocol stability. The unofficial
[historical schema](https://gist.github.com/Pupix/1078c64c9bc33809eccfd60556411679)
lists `LolLobbyLobbyBotChampion.botDifficulties` as an array of string
enums, `id` and `championId` as int32, and lobby configuration and party fields.
The [community endpoint index](https://lcu.kebs.dev/) also lists the routes
and five POST fields. These corroborate the shapes only. They do not
establish current availability, omitted-field defaults or a unique
identifier for every lobby. No local fixture demonstrated a missing-field
compatibility contract.

## Capability policy

The unit probe initially failed at `!bot.supports("HARD")` for an EASY-only
bot. `cargo test --locked known_difficulty_must_also_be_advertised` exited
101 before the fix and 0 afterward. The final regression expands the input
through the real catalog load and tries forged jobs.

`Levels::parse` in `src/private_room.rs` examines each record with
`get("botDifficulties")`. The exact local vocabulary is the seven original
UI strings (`NONE`, `EASY`, `MEDIUM`, `HARD`, `UBER`, `TUTORIAL`, `INTRO`)
plus `RSBEGINNER`, `RSINTRO` and `RSINTERMEDIATE` already used in `smoke`.
The last three come from the repository. Current server support for any
particular token requires the individual bot to advertise it.

| Field in an otherwise eligible record | Local state and behavior |
| --- | --- |
| `["EASY","MEDIUM","EASY"]` | Offer EASY and MEDIUM once each, in first-seen order. Reject HARD. |
| `[]` | Advertised empty. Show “No levels advertised” and disable Add. |
| Field omitted | Missing. Show “Difficulty info missing” and disable Add. No fallback. |
| `null`, scalar, object or any non-string array member | Invalid. Show “Invalid difficulty info” and disable Add, including for `["EASY",2]`. |
| `["FUTURE","easy"," EASY"]` | No recognized string. Invalid. No trimming, case folding, aliases or numeric conversion. |
| `["EASY","FUTURE"]` | Only EASY. Each exact string independently describes a level. An unknown string cannot add support or invalidate another recognized token. Structural corruption rejects the entire field. |

Only unique positive integer IDs representable as signed int32 are offered.
The prior behavior for omitted `active` is retained. An explicit value must
be boolean true. Duplicate IDs are excluded even if one row is inactive.
Localized names are retained. Blank, numeric, control-containing and ImGui
marker names fall back to a usable champion name or the decimal ID.
Identity always uses the ID.

## Selection, refresh and mutation

* `src/ui.rs` uses one `BotSelection` in the fourth Game column. Load and
  Reload replace repeated reads on an open combo. Room creation still tries
  an initial load. The UI distinguishes loading, an empty catalog, no
  selected bot and the per-bot states above. A new selection requires an
  explicit click. It rechecks the exact level after a bot click and on
  refresh. A still-valid choice survives a reorder. An incompatible level
  clears without selecting a substitute. Add requires a valid pair and
  remains an explicit action. Team choice is independent.
* `src/game.rs` keeps the catalog with its lobby panel. Existing invite
  reads retire it when a lobby changes, disappears or cannot be read.
  Create, close, queue changes and accepting an invitation retire it too.
  `src/stats.rs` also invalidates it for private-room creation and dodge.
  `src/main.rs` clears it on observed departure from Lobby. Connection
  changes still reset the service and view. Foreground jobs disable the
  controls. Queue and worker errors appear below the room controls without
  a stale success notice.
* `Bots::choice` binds the exact ID, token and team to an immutable catalog.
  Only one stats worker reads and replaces catalogs. Foreground loading
  and FIFO delivery prevent competing same-generation loads. A queued
  `Job::AddBot` must match both the generation and the exact current
  catalog instance. Even an identical reload retires a queued choice.
  The original generation checks on the queue, each LCU call and result
  delivery remain. The service checks shutdown before each Add request.
* `Bots::read` reads the lobby before the catalog, verifies the Lobby
  gameflow phase and reads the lobby again. Both snapshots must describe
  the same named custom lobby. The comparison includes `partyId`,
  `chatRoomId`, `gameConfig.queueId`, `mapId` and `gameMode` when present.
  A failed or inconsistent read clears the catalog. Creation also checks
  the requested room name. The successful catalog check uses four GETs
  on the existing worker. Champion-name discovery and post-write team
  checks are separate. There are no new periodic reads or UI network waits.
* `Bots::submit` rejects a bad cached pair without any I/O. It repeats the
  read sequence, compares the result with the original lobby and checks
  the pair against the fresh entries before the only POST. The existing
  smoke caller keeps its narrower preference order and uses the same
  checks. After acknowledgement, the existing bounded team count check
  runs within the same observed lobby. Read failures before and after the
  POST and a lost acknowledgement have separate messages. There is no
  automatic write retry.

The readings cannot detect an unobserved switch between indistinguishable
rooms, nor make the last read and the POST atomic. A dispatched request
can complete after external changes. An increased matching champion count
on the selected team does not prove the applied difficulty or causality.
These limits also apply when optional identifiers are missing. No new
server identifier or idempotency guarantee is assumed.

## Regression evidence

The ten new tests use synthetic JSON. The service tests drive
`Service::run` against the existing strict `Lcu::mocked` queue. An
unexpected request fails the test, and each scripted sequence must be
exhausted. The count comes from these expectations and the separate GUI
transport log. The live client's request counter is unused by mocks.

| Regression | Evidence |
| --- | --- |
| Known versus advertised | Exact intersection, duplicate removal, no aliases, forged level and bot ID rejected with an empty request queue. |
| Missing, empty and malformed | Eight unavailable records retain their distinct states. A forged selection for each makes zero requests. |
| Bot identity | Duplicate, inactive, malformed and out-of-range IDs cannot be selected. Unsafe display strings fall back to the ID. |
| Exact write and lost response | One red RSINTRO POST with the expected five fields. One separate simulated timeout after dispatch, with no replay or misleading success. |
| Failed reads | Zero POSTs on a failed fresh catalog read. One exact blue EASY POST before a failed confirmation GET, with a distinct acknowledgement message. |
| Dispatch revalidation | Removed, inactive, reduced, missing, empty and null capabilities, a different party or queue, and a lobby switch during the read all stop before a POST. |
| Malformed lobby or phase | Positional arrays, a blank room name and a ChampSelect transition are rejected using GET-only scripts. |
| Failed or obsolete load | A changed final lobby and a failed reload clear prior capabilities. |
| Queued choice ownership | Identical catalog replacement, a separately observed room change and a service reset reject the previous job without further requests. |
| Real UI selection logic | A common token survives a bot switch or reordered refresh. Removing that token, changing to an incompatible bot or losing the catalog clears it. Team selection survives. |

## Local Windows verification

Evidence is under ignored `target/phase1.4-a2b593d9eace/`. Windows 11 Pro
x64 build 26300.10251 used the installed stable `x86_64-pc-windows-msvc`
toolchain, Rust/Cargo 1.100.1, Clippy 0.1.100, rustfmt 1.11.0-stable,
vcpkg 2026-11-30 and FreeType 2.15.0 for `x64-windows-static`. The
previous inventory recorded MSVC 19.52.37029 and SDK 10.0.26100.0.
The command shell prepended the user's Cargo bin directory, set
`VCPKG_ROOT` to the installed instance under `%LOCALAPPDATA%\Tools\vcpkg`
and retained `+crt-static`. No tools or dependencies were updated.

| Command | Result | Evidence |
| --- | --- | --- |
| `cargo fmt --all --check` | PASS 0 | `final/results.log` |
| `cargo clippy --all-targets --locked -- -D warnings` | PASS 0 | `final/clippy.log`, zero findings |
| `cargo test --locked` | PASS 0 | `final/debug.log`, 114 passed |
| `cargo test --release --locked` | PASS 0 | `final/release.log`, 114 passed |
| `cargo build --release --locked` | PASS 0 | `final/build.log` |
| `git diff --check` | PASS 0 | Tracked changes. Both new paths also passed separate whitespace checks in `final/integrity.log`. |

Both runs passed the same 104 original and ten additional tests, with zero
failed, ignored, measured or filtered out. The name and body comparison
in `final/coverage.log` found zero prior test changes. The earlier focused
`cargo test --locked bot` matched only nine names and exited 0. Only the
final full runs count toward acceptance. The 34 inputs recorded in
`final/tested-sources.csv` matched the tested working tree. The release
executable `target/release/f1t-rust.exe` has SHA-256
`AD851F86F3E83FB2B9D565C8B451048A3910A17741CB0CAB3F6B0362D4683787`.

### Offline interactions and rendering

The standalone `--bot-test` in `src/main.rs` and
`src/private_room/fixture.rs` renders the production bot controls in a
four-column Windows fixture. It bypasses preference loading and saving,
client discovery, live workers and normal Game actions. The fixture
supplies fixed JSON, simulates membership and records POST bodies. It
uses the production parser, selection, job construction and submission
logic synchronously. Unit tests exercise service dispatch and stale jobs
separately. No URL override or real client is involved.

The harness used fresh child APPDATA directories, checked process and
window ownership, and bounded startup and exit waits. The `bot-layout/`
probe and the `bots/` action run both exited 0. The latter sent 36 Windows
mouse clicks. `bots/actions.log` records the clicks, frame names and
unchanged configuration. `bots/stdout.log` and the assertions in
`bots.ps1` establish the request counts independently of screenshots.
All 13 action frames were inspected at 765 × 560 with Direct3D 11.

| Interaction | Result and files in `bots/` |
| --- | --- |
| Load, select Ashe and open the level list | Only EASY and MEDIUM appear once in `restricted.png`. Selecting EASY enables Add in `easy.png`. |
| Switch to Darius, then try empty, missing and null metadata | The incompatible level clears in `switched.png`. Garen, Lux and Sona show separate readable disabled states in `empty.png`, `missing.png` and `invalid.png`. Clicking disabled controls yields zero writes. |
| Choose MEDIUM on Ashe, switch to Darius and back, click Add | `preserved.png` retains MEDIUM. `added.png` shows one simulated POST. The log confirms champion 22, MEDIUM, team 100, MIDDLE and empty UUID. |
| Change the simulated advertisement to HARD and click Add with the old selection | `obsolete.png` shows the old selection before the click. `rejected.png` shows rejection and no selected replacement. `reloaded.png` contains only HARD. Zero additional writes. |
| Choose HARD, change the simulated party with the name unchanged, then click Add | `stale.png` shows the rejected operation. Load restores an unselected catalog in `new-lobby.png`. Total POST count remains one. |

Other checks used the same executable. All generated images were visually
inspected. Paths below are relative to the evidence directory.

| Release arguments | Outcome |
| --- | --- |
| `--capture-layout target\phase1.4-a2b593d9eace\layout\stats.ppm --no-font-cache` | PASS 0. The P6 RGB image was 765 × 560 with max value 255 and 1,285,200 payload bytes. Its hash matched Phase 1.3. History, champion statistics and players remained readable in `layout/stats.png`. |
| `--capture-automation CASE target\phase1.4-a2b593d9eace\automation\CASE.ppm` | PASS 0 for ack, confirmed, reject, unknown, stale, instant, late, ban, chat. Each ran 16 samples and one current simulated write. The obsolete rejection was ignored. All nine 765 × 560 P6 captures retained readable feedback. See `automation/results.log` for expanded commands. |
| `--patch-test` | PASS 0 twice. Automatic and manual recovery each issued one simulated Counter request for 16.22. The manual click completed at 1,417 ms. All five `automatic/` and `timed/` images matched Phase 1.3. |
| `--preferences-test` | PASS 0 twice. Cancel, close again, failed Retry and discard preserved the ten malformed bytes and their timestamp. Removing a temporary obstruction allowed explicit Retry to persist the edit and unknown field. See both `preferences/actions.log` and `preferences-retry/actions.log`. |

## Review and acceptance

Two independent read-only reviewers assessed the design, implementation
and corrections. The metadata reviewer identified Serde's ability to
deserialize positional arrays into structs and a display-name fallback
that bypassed validation. The object guard and shared display predicate
now have regressions. The UI reviewer caught the interactive fixture's
unset exit flag and unclear queue and post-acknowledgement failures. The
fixture records a successful render, with subsequent rendering errors
still fatal. The harness independently verifies outcomes. Preflight and
post-write read failures have distinct messages and tests. Both reviewers
reported no remaining blocker after reinspection.

The initial suggestion to pass through unfamiliar but well-formed tokens
was rejected. The application has no evidence for interpreting new values.
Compatible selections may survive a refresh because the user still has to
click Add and each job belongs to the new catalog. No new gameplay or
account automation is enabled. The LCU route, authentication, TLS,
proxy, redirect and generation protections, preference persistence,
patch recovery, automation and native graphics code remain unchanged.
The screenshots and request log use synthetic data only. No live League
or OpenGL verification was performed.

**COMPLETE** for the local Windows and offline criteria. Phase 1.4 remains
unstaged and uncommitted for review. See the [roadmap](rust-migration-roadmap.md).
