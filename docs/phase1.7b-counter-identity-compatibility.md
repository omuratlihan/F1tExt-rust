# Phase 1.7B — Counter naming, localization and identifier compatibility

17 December 2026 · Windows x64 · [Migration roadmap](rust-migration-roadmap.md)

## Checkpoint and environment

The [Phase 1.7A report](phase1.7a-window-performance-dpi.md) accompanied
six unstaged paths on `fix/f1text-window-performance` at
`e64b60e1eb3ec416d919dbe795523c8cf828cc81`, parent
`3821ce2184c44e4302204b5928af6a6a9b04aa29`. The origin was
[omuratlihan/F1tExt-rust](https://github.com/omuratlihan/F1tExt-rust).
The index was empty. Running `pwsh -NoProfile -File target/phase1.7a-a8947eb46110/verify.ps1`
before staging exited 0. It verified 37 inputs, six reviewed files, 147
PNGs, 480 other records, four seals, both 143-test runs, the earlier 139
bodies, 36 samples and the prior workflow checks. The executable, inputs
and seal matched the handoff.

| Phase 1.7A artifact | SHA-256 |
| --- | --- |
| Release, also copied to `baseline/phase1.7a.exe` | `08A1F4D8FAD7F6C0DF5B326972B2EF6706CD59629B1283BBACA51E7B23B1DA0F` |
| Tested inputs | `A120FB5530B948057679C33B263B24BD127AECA7AC844089F87DFD67DE41EABA` |
| Manifest seals | `4D94525F5DB3B4408476485E7DF1C83AF60DDCE5C6A60504BCDEFF5CFC7576D6` |

The only commit was `a1869f2a9da77b4061ada0289988179a88dcbcec`,
`fix: correct Windows redraw scheduling and DPI handling`, with the
previous HEAD as its parent and tree `a397fcba9cce2dd2d41cbd117ac76902c0dfd2f6`.
The committed blobs matched the pre-staging records for exactly
`docs/phase1.7a-window-performance-dpi.md`, `docs/rust-migration-roadmap.md`,
`native/imgui/imgui_impl_dx11.cpp`, `src/main.rs`, `src/window_fixture.rs`
and `src/window_state.rs`. The local branch `fix/f1text-counter-identity`
started clean there. All Phase 1.7B edits remain unstaged.

Evidence below is relative to ignored `target/phase1.7b-4ce9f526421b/`.
See `baseline/status.log`, `verification.log`, `approved-blobs.txt`,
`checkpoint.log`, `tools.log`, `tools-extra.log` and `freetype.log` under
`baseline/`. Windows 11 Pro 26H2 build 26300.10251, PowerShell 7.6.11,
Rust and Cargo 1.100.1, Clippy 0.1.100, rustfmt 1.11.0,
`x86_64-pc-windows-msvc`, MSVC 19.52.37029, SDK 10.0.26100.0,
vcpkg 2026-11-30 and FreeType 2.15.0 for `x64-windows-static` were reused
with the existing static CRT configuration. No installations, dependency
changes, build changes, native rendering changes or global settings changes.

## Failure and operation inventory

At the checkpoint, [counter.rs](../src/counter.rs) lines 74–126 used the
visible opponent label to build the URL, except for numeric IDs 20, 62 and
888. Removing everything outside ASCII letters and digits loses meaning.
The only pre-fix edit was a regression in `baseline/reproduction.diff`.
`cargo test --locked localized_labels_cannot_choose_the_provider_path`
exited 101. The actual production builder emitted `/lol/matreyi/counters/`
for 11, **Maître Yi**, where the expected segment is `masteryi`.
See `baseline/reproduction.log`. A completely Korean label would yield
an empty string under the old filter, and a missing catalog label such as
`#22` would yield `22`. A misleading label such as “Ashe” on ID 51 would
select the wrong path. That last example is synthetic. No wrong live
client request or misattributed live result was observed.

| Operation and current code | Data and ownership |
| --- | --- |
| Catalog and draft, [stats.rs](../src/stats.rs) 660–727 and [champ_select.rs](../src/champ_select.rs) `panel`, `read` | The LCU summary at `/lol-game-data/assets/v1/champion-summary.json`, then `/lol-champions/v1/owned-champions-minimal` if empty, provides numeric JSON `id` and display `name`. Stats caches and sorts labels as before. The session supplies `theirTeam[].championId` as a positive integer or decimal string on a completed pick cell or at finalization. The current team snapshot supplies the champion. The action marks the cell locked. Hover intent is ineligible. |
| Selection, [ui.rs](../src/ui.rs) `counter_controls` and `View::request_counter` | The user chooses a locked opponent ID. The lane comes from explicit selection, local assigned position or the saved position in [game.rs](../src/game.rs). The local player's champion, pick and ban IDs do not identify the opponent. Two different cells can have identical labels. Widget IDs use numeric IDs. Empty or unsafe labels have a numeric display fallback. |
| Session and patch, [patch.rs](../src/patch.rs) and [main.rs](../src/main.rs) | The local summoner and `/lol-patch/v1/game-version` are independent. Only the latter supplies the required major.minor. The optional Data Dragon version list expands an existing prefix for display. Its reply must match the session and prefix. |
| Provider, [counter.rs](../src/counter.rs) `Request`, `Service`, `parse` | A private, validated slug joins ID, role and patch in the public cache key. The worker drains queued jobs to the newest before a blocking GET. The existing `--counter-probe` uses ID 22 and a live client version. It was excluded from testing. |
| Availability and rendering, [main.rs](../src/main.rs), [stats.rs](../src/stats.rs), [ui.rs](../src/ui.rs) | The LCU worker attempts to refresh the draft, checks the last known phase and game, then reads `/lol-champ-select/v1/pickable-champion-ids`. UI receipts carry session and attempt ownership. Public matchup rows use numeric champion IDs. The UI filters against available champions and the current draft, then looks up localized labels by ID. |

## Verified identity model

[Riot's Data Dragon documentation](https://developer.riotgames.com/docs/lol#data-dragon)
describes localized, versioned catalogs and possible publication delays.
The snapshot uses version 16.24.1 from the
[version list](https://ddragon.leagueoflegends.com/api/versions.json).
The base champion catalogs for
[en_US](https://ddragon.leagueoflegends.com/cdn/16.24.1/data/en_US/champion.json),
[fr_FR](https://ddragon.leagueoflegends.com/cdn/16.24.1/data/fr_FR/champion.json)
and [ko_KR](https://ddragon.leagueoflegends.com/cdn/16.24.1/data/ko_KR/champion.json)
all agreed on 173 pairs of **decimal string** `key` and **textual** `id`.
The localized `name` varies independently. No regional equivalence,
mode-specific variant or automatic roster freshness is assumed.

| Numeric identity | Riot textual ID | Example display labels | Lolalytics path segment |
| ---: | --- | --- | --- |
| 11 | MasterYi | Master Yi, Maître Yi, 마스터 이 | masteryi |
| 22 | Ashe | Ashe, 애쉬 | ashe |
| 145 | Kaisa | Kai'Sa, 카이사 | kaisa |
| 20 | Nunu | Nunu & Willump, Nunu et Willump | nunu |
| 62 | MonkeyKing | Wukong, 오공 | wukong |
| 888 | Renata | Renata Glasc, 레나타 글라스크 | renata |

The [Lolalytics index](https://lolalytics.com/) supplied a unique English
label and build link for each entry. The slug sets on those links and
the 183 distinct Counter links on the public
[Master Yi counters page](https://lolalytics.com/lol/masteryi/counters/?lane=jungle&vslane=jungle&tier=all&patch=16.24)
matched exactly at 173 unique slugs. The indexed
[French Counter page](https://lolalytics.com/fr/lol/masteryi/counters/)
also associates Maître Yi with `masteryi`. Only 62 differs from lowercasing
the textual Riot ID. The [Wukong page](https://lolalytics.com/lol/wukong/counters/)
corroborates that exception. The implementation uses the observed pairs.
It never derives a new slug from that comparison.

Two bounded public metadata reads on 17 December returned HTTP 200.
[Ashe](https://lolalytics.com/lol/ashe/counters/?lane=bottom&vslane=bottom&tier=all&patch=16.24)
had `cid=22` and bottom/bottom. Master Yi had `cid=11`, `champion=masteryi`,
`champName=Master Yi` and jungle/jungle. Both showed counters, ranked,
all tiers, all regions and 16.24. The latter pool contained 89 matchup
records with sampled integer IDs. These were manual checks of public
Qwik metadata. They establish two page contexts and link coverage.
They do not establish all 173 response bodies, all lanes, historic patch
availability, a stable API or end-to-end application interoperability.
The local synthetic 16.22 examples are historical fixture data.

**Maintenance.** [identifiers.rs](../src/counter/identifiers.rs) is a
reviewed 16.24 snapshot. `public/` contains the three JSON catalogs, the
index link references in `links.csv`, `counter-links.txt`, `context.log`,
`masteryi.log`, `roster.csv` and `join.ps1`. Running
`pwsh -NoProfile -File "$e/public/join.ps1"` on the saved inputs checked the
exact numeric pairs against source, exit 0. For a new snapshot, use a
fresh folder, check the client's identity contract and Riot versions,
match unique English labels to provider link text after HTML decoding
and removal of markup and the Build suffix, and confirm each segment
also occurs on Counter links. Investigate renames and exceptions explicitly.
Review the changes and update the snapshot test and references together.
An unknown, absent or conflicting mapping stays unavailable until reviewed.
Do not copy a new label into a URL. The provider map needs no external
roster download at runtime. Stats still reads the local client catalog.

## Behavioral and security checks

- The request signature still accepts the caller's label for compatibility.
  Resolution uses only the positive numeric ID. A missing local label can
  use a verified ID and show `#id`. A missing or malformed locked ID,
  contradictory picks for one cell or an unsupported mapping cannot
  supply a guessed request. Duplicate roster IDs, shared slugs and
  segments outside nonempty lowercase ASCII letters and digits fail closed.
  An LCU alias has no authority over the path.
- `reqwest::Url` builds path segments and query pairs under the fixed
  `https://lolalytics.com` origin. Only the validated slug, fixed path,
  lane enum, tier and parsed patch go on the wire. There is no endpoint
  option, credential, player ID, game ID or client label in the URL.
  The separate public client retains default TLS verification, disabled
  proxies and redirects, three-second connection and eight-second total
  limits, and a 3 MiB body bound. Loopback TLS, credentials, route guards
  and generation checks in [lcu.rs](../src/lcu.rs) are unchanged.
- The [Phase 1.2 lifecycle](phase1.2-patch-metadata-recovery.md) remains.
  Version components must be nonempty ASCII digits, the first two fit
  `u16`, the major is nonzero and the prefix keeps its spelling. A query
  owns its reply channel. Checks occur every 250 ms while loading. The
  initial read has at most three automatic retries after 2, 4 and 8 seconds.
  Only a failed patch exposes **Retry patch**. A mapping error leaves the
  player, statistics, selection, role and patch intact and clears outstanding
  Counter work. It has no automatic or manual provider retry.
- The public cache keeps the 30-minute lifetime and 32-entry limit.
  A hit rebinds its result to the new request. Session, generation, game,
  draft, locked enemy, role, patch and pending attempt guard publication.
  The attempt distinguishes A → B → A and explicit provider retries. A known
  account replacement or disconnect resets the session. A first identity
  may still arrive after patch recovery. Losing the pick clears selection.
  Local action changes invalidate matchup work. Locale-only changes preserve it.
  Blocking requests can finish after invalidation.
- The worker publishes a changed draft separately from the availability
  receipt. A failed gameflow phase read yields no new snapshot. A failed
  session read can publish an inactive draft and clear Counter. The
  client state can change before the next successful observation.
  The worker takes the IDs out of its model so a rejected reply cannot
  reappear in a subsequent snapshot. The UI carries accepted IDs only while
  the current check remains valid. It hides old IDs during queueing and
  loading. An availability-only Retry keeps the same provider attempt.
  Provider failure retains a distinct Retry path.
- Parsing requires a single matching navigation context, numeric champion
  ID, lane, opposing lane, patch, page, mode, tier and region. If supplied,
  the provider's champion segment must agree too. Labels such as
  `champName` are presentation. Matchup rows carry integer `cid`, directly
  or through a base-36 pool reference. Unknown and fractional IDs are
  omitted. The direction, minimum 200 games, sample weighting, sort,
  duplicate removal and limit of three available suggestions remain. A missing
  local row label renders its own number. A mismatched result envelope
  cannot satisfy another pending request.

## Changes and deterministic checks

Seven Rust paths changed. `src/counter/identifiers.rs` contains the map
and validation. `src/counter.rs` owns the request, HTTP client, cache and
parser. `src/champ_select.rs` validates locked enemy cells. `src/ui.rs`
separates labels, selection, retries and pending work. `src/stats.rs` and
`src/main.rs` isolate pickability and dispatch updates. `src/main.rs` also
routes the isolated [Counter fixture](../src/counter/fixture.rs) and adds
two OpenGL variants of the existing offline window workloads. The only
other changes are this report and the roadmap.

All commands below ran from the repository root. In PowerShell,
`$e = 'target/phase1.7b-4ce9f526421b'`. See `check.ps1`,
`final/results.log` and the corresponding full logs in `final/`.
After the session interruption, `$v = "$e/v2"` held a fresh run of
`pwsh -NoProfile -File "$v/check.ps1"` and
`pwsh -NoProfile -File "$v/coverage.ps1"`, both exit 0. The full logs
are in `v2/final/`. The same nine changes were present, the original
39 build inputs matched and there was no running build or fixture to
resume. Both test lists, body records and the release hash matched.

| Command | Exit | Observed result |
| --- | ---: | --- |
| `cargo fmt --all --check` | 0 | Clean |
| `cargo clippy --all-targets --locked -- -D warnings` | 0 | Clean |
| `cargo test --locked` | 0 | 153 passed |
| `cargo test --release --locked` | 0 | 153 passed |
| `cargo build --release --locked` | 0 | Windows release |
| `cargo test --locked counter` | 0 | 16 passed |
| `cargo test --locked -- patch:: ui::tests::same_patch ui::tests::patch_ ui::tests::counter_recovers` | 0 | 7 passed |
| `cargo test --locked window_state::` | 0 | 4 passed |
| `cargo test --locked -- honor:: postgame::` | 0 | 40 passed |
| `cargo test --locked -- ready:: automation:: champ_select::` | 0 | 31 passed |
| `cargo test --locked -- preferences:: private_room:: capture:: lcu::` | 0 | 31 passed |
| `cargo test --release --locked client_performance::tests:: -- --test-threads=1` | 0 | 5 passed |
| `pwsh -NoProfile -File "$e/coverage.ps1"` | 0 | Names, body hashes and setup diff |
| `git diff --check` and `git diff --cached --quiet` | 0 each | Clean tracked whitespace and empty index |

Focused filters overlap. Both complete runs had zero failures, ignored,
measured or filtered tests. `final/coverage.log`, `bodies.csv` and
`{debug,release}-tests.txt` under `final/` show 143/143 prior names,
141 identical LF-normalized test bodies and ten additions. Two old UI tests
could enqueue with a phase and game alone. That would permit a missing
or unlocked opponent to own a request. The tests now set an active draft,
locked Ashe and the actual selection. The second repeats the selection
after changing player to exercise the same matchup on both sides.

- `counter_recovers_after_patch_timeout_without_reloading_player_or_statistics`
  gained three setup lines.
- `same_patch_and_matchup_cannot_accept_another_players_late_results`
  gained four setup lines.

Removing just those seven lines restores both original hashes. Both
reviewers checked this independently. No assertions or original steps
were removed or reordered. The new cases exercise the reproduced path,
locale collisions, duplicate assignments and mappings, malformed IDs,
unsafe segments and labels, unknown roster entries, Qwik context and row
types, cache partitioning and rebinding, invalidated attempts, retry
counts, availability and selection recovery. They use controlled replies
and versioned examples from the join above. The LCU and provider fixtures
are synthetic. The offline join checks textual Riot IDs. The draft
reader requires no textual Riot ID.

**Intermediate results.** The original failing regression is preserved.
`first-clippy.log` and `second-counter.log` caught a borrow in a new test.
`third-counter.log` retained an 11/12 run where a text replacement for 22
also changed 222 and broke the JSON test input. Structured edits now check
the intended error. `first-check.log` records a driver that tried to read
a nonexistent empty formatting log after exit 0. The driver now creates
the log first. Two supplementary pixel-analysis invocations exited 64
and 1 due to script path quoting and missing drawing assembly references.
The corrected analysis exited 0. See `final/results.log`, `dpi-pixels.log`,
`checkbox.log` and `dpi-comparison.log` in `final/`.

## Offline Windows evidence

`pwsh -NoProfile -File "$e/windows.ps1"` ran 13 default drivers, all exit 0.
`final/windows.log` includes executable hashes, times, individual commands
and exits. `regression.log` records the nine nested regression drivers.
The scripts start the requested fixture with isolated application data
and verify the expected process/window before sending messages. Negative
mode tests expect nonzero child exits. Preserve the directories and use
a fresh evidence root for any rerun.

### Counter

Run the release binary with `--counter-test` alone in isolation.
The initial frame and six Enter presses produce the following Direct3D 11
sequence. `counter.ps1` uses timed key messages and checks the resulting
trace and exact requests. Three extra or mixed argument
sets exited 1. This mode has no live client worker. It seeds the session,
game 42, patch, locked selection, role and availability. It exercises
the rendered Counter controls, UI request scheduling and deduplication,
request and URL, cache, parser, result ownership and recommendation
filtering. Fixture dispatch is synchronous. A closure
substitutes fixed Qwik bytes for HTTP. It also holds back one result.
The mouse selection, real LCU and worker-thread timing are outside this
fixture. Separate tests feed the draft reader and control response order.

| Frame in `counter/` | Selected ID and label | Segment or status | Cumulative jobs / simulated GETs |
| --- | --- | --- | ---: |
| `0-english.png` | 11 Master Yi | `masteryi` | 1 / 1 |
| `1-french.png` | 11 Maître Yi | Same active result | 1 / 1 |
| `2-punctuation.png` | 145 Kai'Sa | `kaisa` | 2 / 2 |
| `3-unsupported.png` | 9999 New pick | Unsupported champion ID | 2 / 2 |
| `4-pending.png` | 62 Wukong | `wukong`, loading | 3 / 3 |
| `5-recovered.png` | 22 Ashe | `ashe`, late 62 rejected | 4 / 4 |
| `6-cached.png` | 11 Maître Yi | `masteryi`, cache hit | 5 / 4 |

`counter/stdout.log` records the four complete URLs, attempts, parsed
contexts and receipt decisions. Each used the same query as
`https://lolalytics.com/lol/masteryi/counters/?lane=bottom&vslane=bottom&tier=all&patch=16.24`.
The selection recovered with one request. No additional job ran during
the unsupported state. All seven images were visually checked.
The compact button may shorten a long label. The fixture line shows it
in full. Results show Caitlyn, Sivir and Tristana for 51, 15 and 18.
The delayed 62 response had a different leading ID, 222. It never appeared
under Ashe. Korean identity was tested in code only.

### Prior workflows

All paths here are under the evidence root with a second set under `v2/`.
Both runs used the same release executable. The seven Counter PNGs matched
byte for byte. `final/gui-regress.log` and the individual scripts record
child arguments and exits. Each normal fixture expected exit 0.

| Command or workload | Checks |
| --- | --- |
| `--capture-layout <ppm> --no-font-cache` | 765×560 Stats PPM, SHA-256 `7F81FBEA6FC4405ADB0324FD7EE14BEE078A99F8D67F1F75E043578603A670E1`, same as the previous reference. The font cache checks also used cold, warm, checksum damage, short header and explicit `--opengl`. |
| `--preferences-test` | The 10 malformed bytes, hash and timestamp survived Cancel, failed Retry, Escape and exit without saving. Retrying after repair saved `noAdmin` and retained `future.keep`. Also checked a writable file with the write path obstructed, a separate Escape sequence and minimized close recovery. |
| `--patch-test` | Automatic and manual recovery each logged one simulated lookup on 16.22. The manual release and retry frame completed at 1571 and 1740 ms, then 1409 and 1591 ms on repeat, before the first two-second deadline. The minimized case sent Enter while iconic and observed recovery after restore. No exact enqueue time is inferred. Tests separately reject stale versions and account replacements. |
| `--capture-automation <case> <ppm>` | `ack`, `confirmed`, `reject`, `unknown`, `stale`, `instant`, `late`, `ban` and `chat` each recorded exactly one simulated write over 16 observations. The focused suites also check duplicate prevention. `honor-lost` and `lobby-lost` were rendering only, with no dispatch. |
| `--bot-test` | One simulated POST per run for 22, MEDIUM, team 100, MIDDLE. No invalid POST or replay on a disabled click, changed levels or retired lobby. |
| `--capture-state-test <case>` | `off`, `rejected`, `unavailable`, `removal` and `mismatch` used simulated setter and readback results. No real capture setting or effectiveness test. |

### Scheduling and DPI

`--window-test` used `idle`, `active`, `continuous` and `opengl`.
The new isolated `opengl-active` and `opengl-continuous` options select
the same active and continuous workloads for OpenGL. They make no changes
to window scheduling or the renderer. The process and window reported
per-monitor v2 and 120 DPI. The initial native 125% and the five F-key
steps (100%, 125%, 150%, 200%, back to 100%) produced six alternating
checkmarks and six modal cancellations per renderer. Only the initial
scale was native. The physical sizes were 956×700, 765×560, 956×700,
1148×840, 1530×1120 and 765×560. The logical design remains 765×560.

- `bench/C-transitions` and `bench/GL-transitions` each exercised four
  actual minimize/restore cycles and a final close while iconic. The
  first run counted 74/73 worker notifications over the cycles. Separate
  minimized intervals saw 11/12 notifications and no presentations.
- In `bench/C-draft` and `bench/GL-draft`, the F6 two-second countdown
  led to 17 presentations each and none over the next three seconds.
  `bench/pointer` checked leave, same physical pixel after scale change,
  the corrected target, two Escape actions and redraw without presenting
  on a simulated invalid surface.
- The hidden preferences deadline saved 825×557 with the edit and unknown
  key preserved after about 554 ms on the first run. The patch and
  malformed preferences cases also covered minimized work and recovery.

### Image comparisons and retained anomalies

The first visual inspection covered the original Counter frames and
the `inspection/` sheets. `compare.ps1` and `compare-a.ps1` compared
hashes against sealed historical references. 44/56 Phase 1.6 images
matched exactly. All 12 differences were preference cases. Against
Phase 1.7A, 87/112 matched. The 25 different frames comprised 15
preferences images with changing paths, times, process data or dialog
shading, two worker counts and eight DPI captures. See `final/compare.csv`,
`compare-a.csv`, `pixel-comparison.log`, `brightness.log` and
`dpi-comparison.log` under `final/`. The checkmark pixel counts were
0 → 33 → 33 in both current Escape sequences. The historical missing
checkmark is unexplained. Both renderers had 67, 0, 67, 0, 150 and 0
bright checkbox pixels over the six DPI steps. The differences included
hover and dimming levels and, for three OpenGL frames at 200%, rows
1042–1119 of a client taller than the display.

Supplementary `windows.ps1 -Only edges` exited 1. In that OpenGL run
the modal cancelled, but a prior synthetic checkbox click had no effect.
The child exited 0. The script stopped before Direct3D. `edges-repeat`
used the same input sequence, `edges-a` ran the archived Phase 1.7A
release and `edges-control` added a pointer move. These drivers exited 0
and all six interactions passed on the two renderers. In `bench/edge*`,
the checkbox had zero bright pixels in the failed run and 150 on every
follow-up. The settled and shifted dialog background was uniform at
all three sampled heights. After moving the window up and cancelling,
two OpenGL captures retained exactly rows 0–126 from the prior frame.
`edge-evidence.ps1` and `final/edge-pixels.log` preserve the pixel checks.
The extra move is not an established fix. The click miss and offscreen
readback are separate observations.

The repeat `pwsh -NoProfile -File "$v/windows.ps1"` exited 0 including all
13 default drivers. Both transition cases received 75 worker events,
then 12 and 11 in the minimized intervals, with no minimized presentations.
The draft and DPI outcomes repeated. The minimized save took about 569 ms.
The same 44/56 and 87/112 reference counts held. Comparing the two
Phase 1.7B runs directly gave 102/123 identical frames, including all
seven Counter states. `v2/final/repeated-frames.csv` and the visually
checked `v2/inspection/differences-*.png` cover the 21 differences,
15 preference frames, three worker counters and three OpenGL modals.

A separate `windows.ps1 -Only reveal` run exited 0. It measured the
client origin with `ClientToScreen` and captured the OpenGL sequence
twice per binary in checkpoint, candidate, candidate, checkpoint order.
The normal origin was y=38 on a 1080-pixel screen, placing rows 1042
onward below the display. Raising the window moved the origin to y=−127.
The first **checkpoint** capture retained dimming above the visible
area after Cancel. All four captures upon returning the top to view
matched the clean cancelled image, including after additional input.
See `bench/reveal-*`, `final/gui-reveal.log` and `inspection/reveal-*.png`.
This establishes a pre-existing offscreen capture discrepancy. It does
not identify the responsible layer. No current reproducible regression
in visible controls or Counter was established.

### Focused invalid-surface check

`rounds.ps1` and `gl-rounds.ps1` used the prior continuous workload,
five-second warmup, F8/F9 counters and 30.15-second requested interval.
An actual minimized iconic 0×0 client and F5 simulated invalid surface
on a visible 765×560 client were measured separately. There was no
resize in any sample. The 360 Hz host had 32 logical processors.
The table pairs the original run with its repeat. See `bench/measurements.csv`
and `v2/bench/measurements.csv` for process counters and in-app elapsed
times. The process and Stopwatch columns use decimal commas. The
in-app `Sample` column uses a decimal point.

| Renderer and case | Process CPU seconds | Stopwatch seconds | One-core % | Machine % | Wakes | Redraws |
| --- | --- | --- | --- | --- | --- | --- |
| DX11 minimized | 0 / 0 | 30.158215 / 30.1622829 | 0 / 0 | 0 / 0 | 1 / 19 | 0 / 0 |
| DX11 F5 | 0 / 0.015625 | 30.1607334 / 30.1663858 | 0 / 0.051796 | 0 / 0.001619 | 1 / 7 | 0 / 0 |
| OpenGL minimized | 0.078125 / 0.109375 | 30.1531973 / 30.1556996 | 0.259094 / 0.362701 | 0.008097 / 0.011334 | 1 / 7 | 0 / 1 |
| OpenGL F5 | 0.125 / 0.109375 | 30.1632914 / 30.1641845 | 0.414411 / 0.362599 | 0.012950 / 0.011331 | 1 / 4 | 0 / 0 |

One-core percent is 100 × process CPU / elapsed. Machine percent divides
that by 32. Zero CPU means below counter resolution. Every sample had
one wait per wake, **zero expired waits and zero presentations**.
The single repeat OpenGL redraw while minimized did not present.
This is a regression check for sustained spin. It makes no speedup
claim and does not repeat the 36-sample Phase 1.7A benchmark.

## Review and integrity

The same local Windows session continued after interruption. Session
metadata and the original spawn arguments show `gpt-6.3-astra` with
`max` for the primary and `gpt-6.3-astra` with `xhigh` for each of two
independent read-only reviewers. See `v2/final/configuration.log` and
`final/review-notes.md`. Only the primary changed files and ran Git.

- **Identity** checked the 173 joins, unique paths and Wukong exception,
  localized labels, patch assumptions and malformed identities. Its
  findings led to guarding locked opponents and conflicting cells,
  scoping the runtime roster statement and distinguishing a failed
  draft refresh from a new observation.
- **Routing** checked origin and query safety, cache membership, receipt
  ownership, counts and the actual production path. The review found
  reselecting A after unsupported B could accept the first A's reply,
  and stale pickability could leak through a worker snapshot. Attempt
  checks, clearing invalid work and separating the draft from the
  availability receipt address these. An explicit role now survives
  until opponent selection. The review also flagged the malformed
  negative test input and checked the offscreen pixel boundaries.

Both reviewers rechecked the final Rust changes and approved the
two setup-only test changes. No unresolved blocking findings remain.
The supplementary input miss stays open because the log and image
agree on the failure and the repeats do not explain it.

| Artifact | SHA-256 or verification record |
| --- | --- |
| `target/release/f1t-rust.exe` | `21C688C9036A86AB5CC96EF142ADA7459AB120C708D767A2411845067587BC28` |
| `final/tested-sources.csv`, 39 inputs | `857C5426E4AB92691E21C0113A2E103051A70BE80588166180563C7DB17C090C` |
| Exact patch and worktree | `final/implementation.diff`, `status.log`, `scope.log` and `git.log` under `final/` |
| Nine reviewed paths including this report | `final/reviewed-files.csv` |
| All PNGs, including contact sheets | `final/screenshots.csv` |
| Other records, including original failures and the repeat | `final/records.csv` |
| Four manifest hashes and final verification | `final/seals.csv`, `final/record.log` and `final/verify.log` |

`pwsh -NoProfile -File "$e/confirm-runs.ps1"` checked both runs, exit 0.
The final scripts use the same invocation with `git-evidence.ps1`,
`record.ps1` and `verify.ps1`, each exit 0. `scope.ps1` checks branch,
parent, committed blobs, exact paths, UTF-8, whitespace, final newlines,
conflict markers and relative links. Each new file has a separate
`git diff --no-index --check -- /dev/null <path>` result of 1 with
empty diagnostics, as expected for a new file. A read-only
`git apply --check --reverse` check of the nine-path patch exited 0
against the final working tree. The verifier rehashes
the files and checks manifest membership against the directory listings.
The two producer and verification logs are outside the seal. The report
is itself hashed, so the final manifest digests are recorded separately
in those logs and the handoff.

## Verdict and next milestone

**COMPLETE for the scoped Phase 1.7B Windows and offline acceptance.**
The verified public snapshot supports local identity resolution. The
application was not connected to a real account or tested end to end
against a live provider. Availability depends on the latest observed
draft. Unknown future IDs, unverified aliases and incompatible provider
responses remain unavailable. No push, merge or Phase 1.7B commit.

Recommend Phase 1.8 for Windows regression reliability and verification
planning. Use a fresh local Windows session on the verified workspace,
GPT-6.3 Astra at Max, and two independent read-only GPT-6.3 Astra reviewers
at xhigh. One should examine temporary-file isolation, backup races and
repeatability. The other should examine window event ordering, input
and screenshot evidence and the bounds of protocol claims.

1. Preserve both historical backup failures from the intermediate
   Phase 1.7A release run. They did not recur here. A temporary directory
   collision remains a hypothesis.
2. Investigate the historical Escape screenshot, first DPI click
   discrepancy, additional 200% checkbox miss and offscreen capture
   behavior. Keep the failed traces alongside the passing repeats.
3. Keep terminal-empty Honor outcomes conservative. Native mixed-DPI
   monitor changes, older Windows, actual HWND reuse, automatic OpenGL
   fallback, live client and provider interoperability, and actual
   capture settings and effectiveness remain unverified. Any live work
   requires separate authorization. Phase 1.8 has not started.
