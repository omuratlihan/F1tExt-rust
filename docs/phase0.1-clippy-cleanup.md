# Phase 0.1 · Clippy cleanup and Windows verification

**COMPLETE on 17 December 2026.** Strict Clippy went from **10 distinct findings
to 0**. Both test profiles passed all 79 original tests. The release executable
and the synthetic Stats capture passed verification.

## What was tested

The starting point was `chore/f1text-phase0-baseline` at
`199da0e311e98fe193295783f24b15e0193e6207`. Only the untracked
[Phase 0 baseline](phase0-baseline.md) and [roadmap](rust-migration-roadmap.md)
were present as changes. The index and tracked worktree matched HEAD. The
passing results below apply to the **uncommitted edits in six Rust files**.
The [reference commit's results](phase0-baseline.md#strict-clippy-findings)
remain unchanged.

The run reused Windows 11 Pro x64 (10.0.26300), stable `x86_64-pc-windows-msvc`,
rustup 1.29.3, rustc and Cargo 1.100.1, rustfmt 1.11.0-stable, Clippy 0.1.100,
MSVC 19.52.37029 and Windows SDK 10.0.26100.0. vcpkg 2026-11-30 supplied
FreeType 2.15.0 for `x64-windows-static`. The child shell resolved Cargo from
`%USERPROFILE%\.cargo\bin` and inherited `VCPKG_ROOT=%LOCALAPPDATA%\Tools\vcpkg`.
The project retained `+crt-static`. No tool, target, triplet or warning policy changed.

Local evidence is under `target/phase0.1-fe7ca757342a/`. See `versions.log`,
`child-env.log`, `initial-status.log`, `initial-hashes.csv` and `tested-sources.csv`.
The directory is ignored by Git. Earlier logs and captures were preserved.

## Diagnostics and review

The initial strict run exited 101. Cargo reported 10 errors for the binary
and 10 for its test target. Deduplicating by source location and lint gives
the same 10 sites as Phase 0. Locations below refer to the original `src/` files.

| Site | Exact lint | Original code and correction | Behavior checked |
| --- | --- | --- | --- |
| `font_cache.rs:76` | `clippy::chunks_exact_to_as_chunks` | Decode fixed `chunks_exact(4)` with `as_chunks::<4>()`. Pass arrays directly to `from_le_bytes`. | All 11 little-endian fields fit the 44 bytes after the prefix. The redundant length conversion could never fail. |
| `font_cache.rs:210` | `clippy::chunks_exact_to_as_chunks` | Group RGBA bytes into four-byte arrays before mapping `pixel[3]`. | The source has four bytes per texel. Alpha values and order match, including 0 and 255. No change to the direct RGBA or alpha-only paths. |
| `font_cache.rs:232` | `clippy::chunks_exact_to_as_chunks` | Replace fixed `chunks_exact_mut(4)` with `as_chunks_mut::<4>()`. | The same 11 values are copied in little-endian order. The 16-byte prefix and checksum inputs are intact. |
| `postgame.rs:157` | `clippy::collapsible_if` | Combine the optional game ID and nested changed-or-ended check in a let chain. | The active branch still returns even without an ID. Only a changed game or ended state can trigger reset. Existing postgame tests cover session transitions. |
| `stats.rs:128` | `clippy::type_complexity` | Name the nested player, match rows and failure-count tuple `SharedMatches`. | The alias preserves the field's underlying type, tuple order and ownership. Shared match tests and the Stats fixture still use it. |
| `stats.rs:244` | `clippy::manual_checked_ops` | Replace the manual guard and repeated divisor with `NonZeroU64::new(wins + losses)`. | The sum is evaluated first. Zero skips multiplication and percentage output. Positive totals retain integer truncation. The existing label test exercises both cases. |
| `ui.rs:1303` | `clippy::needless_range_loop` | Enumerate the mutable row slice `[..=right.len()]` instead of indexing by range. | Includes the empty prefix and the final cell for up to 50 Unicode characters. The distance recurrence is unchanged. |
| `windows_ops.rs:282` | `clippy::manual_is_multiple_of` | Express odd byte length as `!bytes.is_multiple_of(2)`. | The same odd lengths fail before constructing a UTF-16 slice. Zero still reaches the remaining checks. |
| `windows_ops.rs:283` | `clippy::manual_is_multiple_of` | Express the unaligned address check as `!text.is_multiple_of(2)`. | Same two-byte alignment, short-circuit order, checked end address and bounds. Handle lifetime and error returns are unchanged. |
| `main.rs:1081` | `clippy::collapsible_if` | Join the optional Counter request and nested send-error condition. | `take()` runs once. Only a present request moves into `send`. Only failure clears the pending value and reports the existing error. |

The diff leaves LCU destinations, authentication, generation checks, automation
timing, atomic operations, preferences and recovery paths intact. No change to
unsafe blocks, graphics resource ownership or the Windows API calls was needed.
No lint exemptions or repository tests were added. The original tests were
unchanged.

## Validation

Commands ran sequentially from the repository root. `results.log` records
`$LASTEXITCODE` captured immediately after each Cargo command with output piped
to `Tee-Object`. Formatting produced no diagnostic output.

| Command | Result | Exit | Local evidence |
| --- | --- | --- | --- |
| `cargo clippy --all-targets --locked -- -D warnings` before edits | FAIL | 101 | `clippy-before.log` |
| `cargo fmt --all --check` | PASS | 0 | `results.log` |
| `cargo clippy --all-targets --locked -- -D warnings` after edits | PASS | 0 | `clippy-after.log` |
| `cargo test --locked` | PASS | 0 | `test-debug.log` |
| `cargo test --release --locked` | PASS | 0 | `test-release.log` |
| `cargo build --release --locked` | PASS | 0 | `build-release.log`, `exe.sha256` |
| `.\target\release\f1t-rust.exe --capture-layout target\phase0.1-fe7ca757342a\layout.ppm --no-font-cache` | PASS | 0 | `stdout.log`, `stderr.log`, `result.log`, `layout.ppm`, `layout-view.png` |
| `git diff --check` | PASS | 0 | Tracked changes. The three untracked Markdown files were reviewed separately. |

| Profile | Discovered | Executed | Passed | Failed | Ignored | Measured | Filtered out | New |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Debug | 79 | 79 | 79 | 0 | 0 | 0 | 0 | 0 |
| Release | 79 | 79 | 79 | 0 | 0 | 0 | 0 | 0 |

Both sets of passing test names matched the 79 unique names in
`target/phase0-native-bf4b93d826d04698903aabbc5384f9e9/tests.log`.
Each harness reported 0.32 s.

A separate, temporary Rust comparison in the evidence directory exercised the
original and edited cache loops and `champion_distance` extracted from source.
Both compilation and execution exited 0.

```powershell
$evidence = (Get-Item -LiteralPath 'target\phase0.1-fe7ca757342a').FullName
$probe = Join-Path $evidence 'compare.rs'
$compiler = Join-Path $HOME '.rustup\toolchains\stable-x86_64-pc-windows-msvc\bin\rustc.exe'
& $compiler --edition 2024 -C target-feature=+crt-static $probe --out-dir $evidence
& "$evidence\compare.exe"
```

The probe compared 256 header and alpha
vectors and 64 string pairs, including empty strings, transposition and the
49/50/51-character boundary. See `compare.rs` and `compare.log`. This check
is outside the Cargo totals.

## Release and visual evidence

The rebuilt `target/release/f1t-rust.exe` was 6,189,056 bytes with SHA-256
`ecbb704d242d65423f89987c76ec2aba3f039e32ff984c7295cb63c9d08adf58`.
One synthetic capture ran. The launcher waited on that process only. It
exited normally within 45 seconds with empty stderr.

Direct3D 11 produced a 765 × 560 P6 image with channel maximum 255, 15 header
bytes and 1,285,200 RGB bytes. Visual inspection of its lossless PNG rendering
alongside `target/phase0-gui-5613fb9b9eb9429c8db3f2abff5787fd/layout-view.png`
showed the same readable match history, champion statistics, player list and
shared matches. No layout change was visible. The PPM hashes also matched.

The fixture bypasses persistent font caching and live client workers. The
comparison probe covered byte transformations only. No live account actions,
Win32 process inspection against a League client, OpenGL run or performance
measurements were part of this check.

## Closure

No unresolved Clippy finding remains. Final checks verified the tested source
hashes, unchanged Git index, original evidence, manifests, lockfile and build
configuration. Only the six source files and three documents are in scope.
No commit or push was made. [Phase 1](rust-migration-roadmap.md#1-stabilize-verified-behavior)
starts with close recovery after a preferences save failure. That behavior
and the conditional Honor question remain deferred.
