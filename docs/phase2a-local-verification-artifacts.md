# Phase 2A local verification and candidate provenance

See [local verification](local-verification.md) for commands and receipt semantics.
Hosted CI remains **DEFERRED**. Public release remains **UNQUALIFIED**.

## Scope and checkpoint

The owner continues to require local development only, even after January 1, 2027.
No remote write, Actions runner, replacement cloud CI, publication or paid capacity.
Keep all required checks in place. Authorization must be explicit before that changes.

The existing local Windows Codex thread continued with fresh PowerShell processes.
The coordinator's current turn metadata reports GPT-6.3 Astra at Max. Two separate
read-only reviewers were launched as GPT-6.3 Astra at xhigh for provenance and
qualification. These settings describe the task records, without external model attestation.
The coordinator performed all edits, Git changes, builds, tests, measurements and visual checks.

The incoming branch was `fix/f1text-regression-reliability` at
`492dbcc0c3d117173e049ae9fce6a1d6ea5ec368` with an empty index and the nine expected
paths. Re-running `target/phase1.8-75e83d241c06/verify.ps1` before staging verified
40 build inputs, nine reviewed files, 550 PNGs, 999 other records and four seals,
six 157-test runs and the original executable. Seal
`327CB5F8932C3D6EAA12C6BC8584F3BBE570ACC995B9E21998CECF1C5553B28B`.
The complete staged patch matched the recorded patch and passed the cached whitespace check.

The only commit was `45de2529f7a144bf439bec6f37a15a130f8c6d4f`, direct child of the
above revision, tree `933ccd3ace97f309f2d80a6ad4acb2b5a4b6f1af`.
It contains six Rust paths (client_performance, controls, preferences, main,
window_fixture and test_dir) and the roadmap, verification matrix and Phase 1.8
report. See `.local-artifacts/phase2a-audit/handoff.log` for the blobs, checks
and branch creation. Phase 2A stays unstaged on `build/f1text-local-verification`.
All 40 previously tested application/build files still have their accepted hashes,
including all test bodies and the native DX11 correction. No application, dependency,
lockfile, native or workflow change.

## Host and evidence limits

Windows 11 Pro x64 26H2, build 26300.10251, PowerShell 7.6.11. Rust/Cargo 1.100.1,
rustfmt 1.11.0-stable, Clippy 0.1.100. The numeric rustup toolchain was absent.
The already installed stable alias reported the pinned release and host with
automatic installation disabled. MSVC tools 14.52.37025, compiler 19.52.37029.0,
linker 14.52.37029.0 and Windows SDK 10.0.26100.0. Disk discovery worked without
relying on installer registration. Child environment selection, verbose Rust
linker and target evidence and three C++ compile lines confirm the x64 MSVC
target, `+crt-static`, `-MT`, DX11 sources and FreeType-enabled ImGui.

The existing vcpkg checkout was clean at
`1a063e61fef35178469e1f944d9b9cf794e41205`. Its recorded tool date was 2026-11-30.
The receipt includes the executable hash, installed status, package lists,
features, ABI and SPDX identities, available BUILD_INFO and pkg-config files,
and installed library/header fingerprints. The target triplet is
`x64-windows-static`. FreeType 2.15.0 had brotli, bzip2, png and zlib enabled,
with brotli 1.2.1, bzip2 1.0.8#6 (tool), libpng 1.6.59#1 and zlib 1.4.
The host helpers were vcpkg-cmake 2026-11-09 and vcpkg-cmake-config 2026-07-21.
Cargo reported the expected seven release libraries from this installation.
Package records and file hashes establish local consistency. They cannot prove
the checkout or cache that originally produced these binaries.

## Implementation and review

- `.gitignore` excludes only the new artifact root in addition to target.
  `rust-toolchain.toml` pins the project. The four scripts under `scripts/`
  implement verification, controlled tooling tests, packaging and extraction.
- Under `scripts/lib/`, common handles subprocesses, input identity and receipts.
  Toolchain and core discover tools and verify command-specific evidence.
  Desktop, interaction, Window.cs, scenarios, surfaces and captures implement
  the gate, Win32 observations, isolation and scenario checks. Bundle reconstructs
  a private flat allowlist. The four changed documents cover operation, results,
  outstanding coverage and future planning.
- Provenance review caught a premature full-qualification calculation, implicit
  Cargo target, missing native command evidence, narrow path inventory and a
  candidate-directory gap. Corrections include explicit target/linker selection,
  actual C++ command validation, Git root checks, reparse rejection, candidate
  exclusivity and same-length negative archive cases. The apparent 156-test
  discrepancy came from the superseded Phase 1.8 directory. The reviewer verified
  the ordinal digest against `r3/final/`.
- Qualification review identified a delay used in place of an output check,
  incomplete line delivery, a fast-exit drain race, the asynchronous restore
  frame and the risk of a blocked PrintWindow. The new driver consumes complete
  lines, drains on exit, checks restore receipts, bounds interactive calls with
  an owned-process timer and checks both atlas outputs. It also verifies the
  high-DPI checkmark after reveal. No new readback ownership claim is made.

## Local commands and attempts

All run IDs name directories under `.local-artifacts/`. Each attempt has
`receipt.json` and a detached SHA-256. Check steps under `evidence/`. The
guide lists the [entry points and official references](local-verification.md).
Commands below were run from the checkout in fresh PowerShell processes.

```powershell
pwsh -NoLogo -NoProfile -File ./scripts/test-verification.ps1
pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Core
```

- The first argument round-trip failed in `tooling-25b1c249e978461fb91485de20f58e4a`.
  Redirected stub output used a legacy code page (0x98 for the Turkish capital I
  with dot and 0x3F for the CJK character). Explicit UTF-8 in the child stub
  preserved the original argument, including spaces, quotes and a trailing
  backslash. The production runner preserves raw bytes.
- `tooling-424ceb4a54254e90b30cc7e3dbe180ca` passed before final hardening.
  `tooling-277e45a63135420d9c0a6e9d41dbecb0` passed all 36 controls on the delivered
  script inputs, exit 0. Expected synthetic failures include native exit 23
  despite PASS output, timeout, interrupted interaction, missing or wrong-run
  observations, stale source, a same-size executable substitution, interference,
  receipt substitution and adversarial archives. The deliberate control FAIL
  and evidence mutation use separate disposable control IDs.
- An offline metadata probe and an offline cargo check verified the child
  paths and compiler trace format. The latter logged a read-only Cargo
  last-use database warning in the sandbox. The qualifying build used normal
  local cache access. Enabling cc command tracing on release reports the
  compiler identification banner and a blank line with Cargo warning prefixes.
  Clippy ran with warnings denied and had no warning or error lines.
- `core-abdedd937b7a4069a7f4fb88912462ca` exited 0. Its fresh
  `target/qabdedd937b7a` reused installed native libraries and cached crates.
  Elapsed command milliseconds were 611 for formatting, 33295 for Clippy,
  25783 for debug, 48592 for release, 11807 for the release build, 178 for
  whitespace and 165 for the empty-index check. All seven native exits were
  0. Both normal-parallel runs reported 157 passed with zero failed, ignored,
  measured or filtered out. All 157 existing names, no new Rust cases.
  The ordered name digest was
  `C2976D5CF8ACCAFA0BDBFADD860106CB7E2B57BB1A9E4CFF8A95812F24B59C60`.
- The 57 source/build/verification inputs, including untracked tooling,
  matched before and after the run. Input digest
  `C5A88DF705C1C1AEFB283C2762C9642A5D9D30B7A4647B86ABAC3A6ABA2472EE`.
  Local native record digest
  `E76046F7CB889CC6B3E4B0BA112EB36BB6E3B5F0938F4346BC1C47CAE04051BB`.
  The Core receipt SHA-256 was
  `26CFFC4834A6986120CEEBAD182339D77BB3E949D4CD057E2F8B96982F1DEF25`.
- Cargo identified f1t-rust 0.1.0, 6,458,368 bytes, copied without rebuilding
  to `candidate/f1t-rust.exe`. SHA-256
  `ED7EFD1F3452484057EFA22DF96C7B34180DF8F74B0A577D76412C8F2BBFF939`.
  This differs from 1.8's
  `A0CA2AAE322EEE54810E1C157DA323611EB7ACCE0BF32F452B4DCFFC8FCD2253`.
  The target directory, explicit triple selection and link context changed.
  The binary contains build paths and a PDB reference. The exact contribution
  of each build difference was not isolated. No normalization or identical
  rebuild claim. Keep the candidate private even with sanitized metadata.
- A deliberate call without `-DesktopReserved` produced
  `desktop-5162463ee7644d6f97dcd2299120d8ea`, exit 1, Desktop BLOCKED,
  zero child commands and Core PASS. The subsequent attempt followed a new
  explicit reservation from the owner.

In `desktop-641f40b47f1643389730c2ddc4c7ce2c` thirteen groups passed.
During the first minimized OpenGL sample Windows reported a changed last-input
timestamp. The gate invalidated the attempt at 00:37:16 local time. The owned
child stopped after 26,934 ms with exit -1, no completed sample and no cleanup
error. Wrapper exit 1, Desktop BLOCKED, Core PASS. The event source was not
identified. The earlier results and 143 images remain separate evidence.
No package can use that attempt. The coordinator additionally hashed these
failure directories under `phase2a-audit/interrupted.json`, SHA-256
`11F52013386F4D16771F8C350D5CB16EE9F3C3D990FA9874B51D4CE7176CD312`.
The wrapper keeps raw failure logs and a sealed nonpassing receipt. Its
per-file evidence inventory is populated on success.

## Reserved Desktop

```powershell
pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Desktop -CoreId core-abdedd937b7a4069a7f4fb88912462ca -DesktopReserved -Reason 'Owner reserved the current desktop after Core and the no-reservation control'
```

The owner reserved the interactive desktop for this run on December 20, 2026.
The fixture reported 120 DPI, a 1920 by 1080 screen, 1920 by 1020 work area,
360 Hz and 32 logical processors. The controller used posted Win32 messages,
process-owned windows, local status observations and isolated child directories.
Physical clicks, live endpoints and native capture settings were outside scope.

- Counter showed Master Yi and Maître Yi against a single request, Kai'Sa,
  unsupported ID 9999 with no new request, pending Wukong, recovered Ashe
  and a cache hit. Four exact simulated GETs, one stale rejection and five jobs.
  Check the diagnostic label for the full name where a narrow button elides it.
- The Stats PPM matched the prior reference. Automatic and manual retry
  delivered one Counter lookup each for 16.22. The manual retry click finished
  about 1097 ms after process start. The minimized retry also recovered.
  Malformed bytes and modification time survived discard. Retry saved the edit
  and unknown field. A separate writable obstruction test verified the pending
  autosave and discard paths. Nine automation fixtures each reported a single
  write over 16 samples, including stale-rejection and ambiguous outcomes.
  Honor/lobby images were rendering-only. The bot fixture emitted exactly one
  valid simulated POST and none on rejected selections. Five simulated capture
  cases checked ordered requests and readbacks.
- On DX11 and OpenGL the visible transition samples each delivered 86 worker
  events, and the minimized samples delivered 11 each with zero presentations.
  Countdown samples each showed 17 presentations followed by zero over the
  quiet three seconds. Both backends produced six checkbox changes and six
  modal cancellations across native 125% and simulated 100/125/150/200% scales.
  A displaced release did not toggle. The visible checkbox region had 150
  bright pixels at 200% and after reveal on each backend. Each DPI sequence
  matched 76 ordered move, button and Escape events, and each discard or repair
  matched 14. Cache cold/warm, bad checksum, short header and OpenGL matched
  the same Stats bytes with the expected atlas rebuild or reuse.
- PNG structure, reference comparisons and operator review are distinct.
  The coordinator inspected the full Stats and localized Counter frames,
  then contact sheets covering 143 PNGs with scaled full frames or native
  top rows for Counter, bot, patch and Settings evidence. Review copies,
  layout parameters and path lists are under `phase2a-audit/`. They showed the
  expected transitions, result labels, checkmarks and modal states. They do
  not establish the contents of an obscured or offscreen desktop surface.

The observations above belong to the interrupted Desktop attempt. Its two
completed DX11 samples used five seconds of warmup each. The 30.1734892 s
minimized and 30.1578365 s simulated-zero wall intervals gave process CPU
deltas of 0 s at counter resolution. Each fixture counted two wakes, two waits,
zero expired waits, zero redraws and zero presentations. A zero delta cannot
establish zero actual CPU use. No completed OpenGL duration or second round
can be inferred from this attempt.

## Limits and next decision

The [verification matrix](phase1-verification-matrix.md) remains in force.
Prior backup and input irregularities lack fully proven original causes.
Offscreen OpenGL pixel ownership, terminal-empty Honor semantics, crash and
restart recovery, native mixed-DPI travel, older Windows, HWND reuse, automatic
OpenGL fallback, live compatibility and capture effectiveness remain open.
Watch high-DPI atlas softness and legacy physical window sizes interpreted as
logical units. A runner terminating after a host crash is not guaranteed to
finalize a log. Keep local and hosted decisions separate.

## Audit disposition

The initial read-only reviews confirmed the corrections, the Core and tooling
results and the need to invalidate the incomplete desktop sequence. No
unresolved product regression emerged. The package refusal control
`package-48908439d4e7454d99fea3768365d5a8` used the blocked Desktop ID.
The real entry point exited 1, produced no ZIP and launched no child.

At that checkpoint Desktop was BLOCKED. The incomplete run remains
ineligible even after a subsequent successful run.

## Second reserved attempt

The owner explicitly renewed desktop availability after the interrupted run.
The coordinator started a new, complete attempt without importing any of
the 13 individual passes. Core artifact and source identity remained unchanged.

```powershell
pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Desktop -CoreId core-abdedd937b7a4069a7f4fb88912462ca -DesktopReserved -Reason 'Renewed uninterrupted reservation after last input timestamp changed in 641f40b'
```

The run ID is `desktop-e93e915aaff944b6af1011f3a53e0c1a`. The manual patch click
finished at about 1115 ms. Both worker runs delivered 86 events and 73 presentations
during transitions, then 11 and 12 events respectively while minimized, with
zero presentations. Both countdown samples gave 17 then zero. DPI receipts
were 38 moves, 36 button changes and two Escape events per renderer. Each
dedicated discard or repair child produced six moves, six button changes and two
Escape events. The two post-reveal checkmarks again had 150 bright pixels.

All 143 new image paths were matched against the first attempt's reviewed
images. Of these, 98 were byte-identical. The coordinator re-inspected the
groups containing all 45 differences. The 31 preference captures show new
diagnostic paths or PIDs, and the four worker images differ around the live
synthetic counter digits. Seven DPI dialog captures differ in background
shading, consistent with capture timing. The remaining three were raised
OpenGL 200% views. The start and check differences were confined to rows
0–126 outside the visible area at client origin y = -127. The displaced-release
negative also differed at two other pixels. The checkbox was empty as required,
and after reveal the frames agreed. No masking was used. The cause of those
two pixels and the precise offscreen readback mechanism remain unproven.
See `phase2a-audit/desktop-e93e915aaff944b6af1011f3a53e0c1a/deltas.log`.

## Completed local gates

Desktop **PASS**, wrapper exit 0, fullLocal true. All 16 driver summaries
and 466 evidence files belong to the new run. It completed in 477.86 s.
The 65 children comprised 52 normal exits and 13 expected CLI refusals
with exit 1. This covers the 61 established launches plus discard and repair
on both backends. The reviewed executable stayed open read-only throughout.
Desktop receipt SHA-256
`63D12B4D7B6768AE230363DEDD5470533AE5EDDB2FDD2C715361D4432767815C`.

All eight continuous-workload intervals ran sequentially following individual
five-second warmups. Each had two wakes, two waits, zero expired waits, zero
redraws and zero presentations. Raw start/end CPU and working-set counters
and fixture timings are in each performance case's `process.json`. This
checks scheduling invariants. No new speedup or true zero CPU claim.

| Driver | State | Wall seconds | Fixture seconds | Process CPU delta, s |
| --- | --- | ---: | ---: | ---: |
| dx-perf | Minimized | 30.1724921 | 30.169857 | 0 |
| dx-perf | Simulated zero | 30.1654501 | 30.160845 | 0 |
| gl-perf | Minimized | 30.1629332 | 30.160026 | 0.140625 |
| gl-perf | Simulated zero | 30.1683597 | 30.164308 | 0.03125 |
| dx-perf2 | Minimized | 30.1603240 | 30.157980 | 0 |
| dx-perf2 | Simulated zero | 30.1603258 | 30.155119 | 0 |
| gl-perf2 | Minimized | 30.1710147 | 30.167626 | 0.109375 |
| gl-perf2 | Simulated zero | 30.1594476 | 30.155599 | 0.125 |

```powershell
pwsh -NoProfile -File scripts/package-local.ps1 -DesktopId desktop-e93e915aaff944b6af1011f3a53e0c1a -ReviewedImages
pwsh -NoProfile -File scripts/verify-artifact.ps1 -PackageId package-7d43987d17574650a8d5ff8fd8658cb4
```

Both wrappers exited 0. The first created the private local candidate
`package-7d43987d17574650a8d5ff8fd8658cb4/evidence/local-candidate.zip`,
2,906,202 bytes, SHA-256
`071CBDD0F494D181C8DCC12000644F71828E0EF1920A3E20734D45627B927E88`.
The second independently reconstructed the five expected payloads and their
inventory, validated all six entries before extraction and rechecked the
extracted bytes. It used
`artifact-3fe60462e9f7426bace6ef7f8febe764/evidence/extracted/`.
The qualified executable, archive member and extracted file matched.
`LICENSE`, `imgui-LICENSE.txt`, `READ-ME.txt` and `provenance.json` accompany
the executable and `inventory.json`. No external fonts, logs, screenshots,
build directories or real preferences are distributed.

The separate smoke command used `--capture-layout frame.ppm --no-font-cache`
with isolated working and user directories. It required graphics and no
pointer input. The archive receipt finished at 21:56:00 UTC and the probe
receipt began at 23:34:54 UTC on December 19. The gap is outside the timed
tests. No continuous desktop reservation across that gap is assumed. The
extracted child exited 0 in 1,235 ms. The coordinator inspected the readable
Stats frame. PPM SHA-256
`7F81FBEA6FC4405ADB0324FD7EE14BEE078A99F8D67F1F75E043578603A670E1`
matched the desktop and historical reference. Package and artifact receipt
SHA-256 values were
`3512CD9AB2794CAE272B3933D934AD8EE28B13179B272A7FEE308A28774B0934` and
`FD7C1F11967C4D34E2530579F32B0478CADF674CB2543388DAF7B0FF76FCE471`.

### Final disposition

Both independent read-only reviewers approved the completed local scope.
The provenance review checked the linked receipts, candidate inventory,
extraction and separate smoke evidence. The qualification review checked
the 65 child outcomes, eight samples, image comparisons and package bytes.
No blocking finding remains. The earlier invalidated attempt stays recorded.

**Phase 2A COMPLETE for local Windows and offline acceptance.** Hosted CI
**DEFERRED**. Public release **UNQUALIFIED**. Local integrity checks cover
the 20 delivery files and compare the tested inputs, original Cargo output,
linked receipts and extracted contents. Final digests are external under
`phase2a-audit/closure-*/` to avoid a self-reference. Keep the specific closure
ID from the handoff. Earlier closures describe interim states only.

No Phase 2A commit, remote operation or workflow change. Under a new
commission Phase 2B can prepare a local workflow draft and review the
remaining machine bootstrap and interactive prerequisites. Use a fresh
Windows session, GPT-6.3 Astra Max where available, and two read-only
GPT-6.3 Astra xhigh reviewers for build provenance and desktop reliability.
Retain the local-only policy until explicit owner reauthorization.
