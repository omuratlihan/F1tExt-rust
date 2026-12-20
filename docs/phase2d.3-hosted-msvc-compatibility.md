# Phase 2D.3 · Hosted Windows compiler profile

December 20, 2026 · [Manual CI contract](ci/local-draft-contract.md) · [Local verification](local-verification.md)

## Why the profile is separate

[Run 1](https://github.com/omuratlihan/F1tExt-rust/actions/runs/50576283271)
at S0 (`9754423dca043495f585cb1598de57e92e0b71ad`) ended with a setup
failure and no surviving inner diagnostic. Its cause remains unknown.
[Phase 2D.1](phase2d.1-bootstrap-diagnostics.md) added bounded diagnostics.

[Run 2, job 156071653082](https://github.com/omuratlihan/F1tExt-rust/actions/runs/50580270225/job/156071653082)
used S1 (`c255eac849f0f52e8fffe2e333fb5150c971c9fd`) for event, workflow and
checkout. Attempt 1 used standard `windows-2025`, image
`windows-2025-vs2026` version `20261213.340.1`. The archived log, job log
and annotation agree. Step 4 failed at `msvc.sdk` in
[Assert-WindowsProfile](https://github.com/omuratlihan/F1tExt-rust/blob/c255eac849f0f52e8fffe2e333fb5150c971c9fd/scripts/lib/toolchain.ps1#L162-L180).
The single matching toolset directory held the file versions in the second
row. The script required the first row. The child and preparation script
exited 1. Neither compiler nor linker ran. The diagnostic found `rc.exe`
in the expected kit, but the full SDK checks were never reached.

| Profile | Toolset directory | cl.exe FileVersion | link.exe FileVersion | SDK directory |
| --- | --- | --- | --- | --- |
| `local` | 14.52.37025 | 19.52.37029.0 | 14.52.37029.0 | 10.0.26100.0 |
| `hosted-windows-2025` | 14.52.37025 | 19.52.37032.0 | 14.52.37032.0 | 10.0.26100.0 |

One observation supports trying this exact hosted pair. The label can
move. Another revision, a mixed pair or a different kit fails closed.
There is no claim of ABI equivalence, identical binaries or future image
stability. No Visual Studio installer runs.

## Call paths and changed files

| Path | S1 boundary and change |
| --- | --- |
| `.github/workflows/windows-core.yml` | Adds a fixed profile assertion and `-HostedCore` for the separate PowerShell process. Manual event, approved SHA, operator checks, pinned checkout, read permission, one standard job and 120-minute limit stay intact. |
| `scripts/lib/toolchain.ps1` | Replaces the one hardcoded pair with `Get-WindowsPolicy`. Discovery combines vswhere and standard installation roots, deduplicates them and requires one matching toolset. Reads file versions at the selected Hostx64/x64 paths, rejects redirection and wrong PE architecture, checks the kit's resource compiler family and hashes sampled tools, headers and libraries. |
| `tools/ci/hosted.ps1` | Checks the runner and dispatch, records the fixed profile and revalidates it on receipt import. Enforces x64 library paths, unique CMake entries, tool paths in native commands and the static triplet. |
| `tools/ci/bootstrap.ps1` | Passes the verified dispatch profile through preflight, vcpkg discovery and post-build recheck. The session probe, Rust install and native acquisition still follow preflight. |
| `tools/ci/diagnostics.ps1` | Uses the selected policy and discovery roots for the bounded failure hint. Names the profile and expected and observed file versions without printing installation paths or environment data. |
| `scripts/verify-local.ps1` | Requires a fresh check of the sealed bootstrap and tooling in the hosted child. No local profile selector is exposed. The hosted switch cannot request Desktop. |
| `scripts/lib/core.ps1` | Records the selected profile and hosted attempt ID. Compares source, native and Rust inputs before Cargo, after the build and at receipt import. A CI marker without the hosted gate cannot default to local. |
| `tools/ci/verify-draft.ps1` and `tools/ci/test-draft.ps1` | Bind the reviewed workflow and shared entry, Core and toolchain helpers. Test policy changes as data. Both policy and diagnostic tests accept the new ignored evidence directory prefix. |
| `tools/ci/test-hosted.ps1` and `tools/ci/test-diagnostics.ps1` | Exercise production selection, failure boundaries, controlled file observations and the Core child using disposable fixtures. |
| This report, `docs/ci/local-draft-contract.md`, `docs/phase1-verification-matrix.md` and `docs/rust-migration-roadmap.md` | Record the historical failure, profile contract, regression scope and remaining qualification. |

The job requires the expected repository, branch, event, workflow ref,
first attempt, matching actors and both Git headers, a clean checkout
and equality of approval, event, workflow and checkout SHAs. The profile
name is fixed by reviewed code. Neither an environment variable nor the
switch establishes GitHub provenance. Local fixtures can simulate the
inputs. A hosted verdict also requires independent GitHub run evidence.

Fresh job-owned homes, empty install and build trees and final
`--binarysource=clear` remain required. Keep vcpkg
`1a063e61fef35178469e1f944d9b9cf794e41205`, the pinned executable,
the [seven-package graph](ci/local-draft-contract.md#dependency-contract)
and FreeType 2.15.0 with brotli, bzip2, png and zlib on `x64-windows-static`.
The vcpkg environment probe and actual debug/release CMake and Ninja
records serve different purposes. The latter record selected tools and
static CRT flags alongside package, ABI, SPDX and library hashes.
Core uses explicit compiler and linker paths, Cargo output, C++ traces
and executable hashes. The local cache and installed libraries remain
local. Their historical producing checkout is partly unknown.

## Local verification

All checks below used the same 69-file execution manifest. The worktree
was dirty on S1 and the index was empty. The PowerShell parser covered
all 21 scripts. The policy validator parsed the four YAML literals as
PowerShell, checked seven helper digests and ran the pinned actionlint
with exit 0. This workflow uses PowerShell only. Optional shellcheck and
pyflakes were unavailable. No YAML body was evaluated by the validator.

| Fresh local command | Exit | Result |
| --- | --- | --- |
| `pwsh -NoProfile -File tools/ci/verify-draft.ps1 -ToolDirectory $tools` | 0 | YAML, command policy and actionlint passed |
| `pwsh -NoProfile -File tools/ci/test-draft.ps1 -ToolDirectory $tools -EvidenceRoot $evidence` | 0 | 40/40 including 34 retained cases, one positive and 39 expected refusals in total |
| `pwsh -NoProfile -File tools/ci/test-diagnostics.ps1 -EvidenceRoot $evidence` | 0 | 24/24 process probes including all 22 previous cases |
| `pwsh -NoProfile -File tools/ci/test-hosted.ps1` | 0 | 95/95 local controls including the original 54 |
| `pwsh -NoProfile -File scripts/test-verification.ps1` | 0 | 36/36 original tooling controls |
| `pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Core` | 0 | Fresh target, local profile, seven gates passed |

The command variables denote the pinned local tools and a new ignored
evidence directory as described in the [contract](ci/local-draft-contract.md#local-policy-tests).
The release build used Rust and Cargo 1.100.1 through the existing
version-checked stable alias on `x86_64-pc-windows-msvc`.

| Core command | Exit | Result |
| --- | --- | --- |
| `cargo fmt --all --check` | 0 | PASS |
| `cargo clippy --all-targets --locked --offline -- -D warnings` | 0 | PASS |
| `cargo test --locked --offline` | 0 | 165 passed, zero failed or ignored |
| `cargo test --release --locked --offline` | 0 | 165 passed, zero failed or ignored |
| `cargo build --release --locked --offline -v --message-format=json-render-diagnostics` | 0 | 6,532,608 bytes |
| `git diff --check` and `git diff --cached --quiet` | 0 each | Whitespace and empty index |

| Identity | SHA-256 |
| --- | --- |
| Execution manifest | `9E163E4EAB5D792A0A7346AC844FBE46EF5DF1DA17C92E1B870F9DA30826F04B` |
| Workflow working bytes | `425BF0C008CD7065DE9064FE49E406EF0514CF26C300F7505BD6D7F4C9FE04A0` |
| Test names in each profile | `D4D4ABCDDF855436DE9F268E18DF37E83678EA4EE30F88B0206DD71DA8BB1CC9` |
| Local executable | `5F042C58A0935C2315CA89A8E8B6B7AC1C19A1DBAD1A0247C58F581F1B00C611` |

Local Core used existing installed dependencies. Rechecking the archived
local native rehearsal against the stricter proof reproduced all 30
record hashes. No package was rebuilt for that check. The first stricter
matcher rejected a genuine FreeType RC dependency scan. The scanner used
forward slashes for the same compiler. Normalize separators for tool
identity and reject any remaining alternate executable. Check static CRT
flags on actual Ninja compile records, excluding the scanner's compiler
argument. No new Desktop or packaging campaign ran. The 16 historical
Phase 3 Desktop groups apply to their original executable only.

## Regression and review results

| Boundary | Fresh local evidence | Result |
| --- | --- | --- |
| Selection and trust | Reject missing, empty, malformed, array and unknown IDs, a marker without dispatch, self-hosted or ARM64 runners, wrong actors, event, repository, ref, SHA, dirty checkout and local fallback. | PASS |
| Exact pair | Real local pair passes. With real local PE and path checks, substitute the observed version strings. They reproduce the S1 refusal under the local policy and pass the hosted policy in a simulated dispatch. Reject the reverse, mixed pairs and later revisions. | PASS |
| Paths, SDK and CRT | Reject absent, ambiguous, redirected or competing selections as applicable. Exercise a 32-bit PE, wrong SDK family, missing header, wrong library architecture, first tool mismatch, extra Ninja tools, duplicate cache keys and dynamic triplet or CRT. | PASS |
| Input continuity | Detect changed source, native hash, bootstrap ID and profile. The copied hosted process uses fixtures for acquisition, native metadata and tooling. Eight simulated children succeed, the sealed receipt is imported and the real Core entry stops intentionally before Cargo with exit 1. | PASS as a simulation |
| Failures and privacy | Wrong profile and wrong pair fail before any acquisition. Exercise missing logs and helpers, canaries, malicious command text, native exit 23 after printing PASS, stale status and harmless stderr. The Actions-style shell can return 1 while the child and file invocation preserve 23. | PASS |
| Workflow | Reject profile removal or substitution, omission of `-HostedCore`, changes to the shared helpers, extra permissions, jobs, triggers and uploads. | PASS |

The controlled mismatch reported `profile=hosted-windows-2025`,
`observed-cl=19.52.37029.0 observed-link=14.52.37029.0` and
`log=written prepare-exit=1`. Detailed records remain private.

The independent native review identified a competing architecture under
an allowed library root and requested a check against real native build
records. The workflow review identified an ambiguous runner mutation,
incomplete coverage of competing command paths and a simulation bypassing
the PE reader. The fixes check x64 library paths, anchor the mutation on
`runs-on`, test native records directly and run the PE reader before
substituting versions. Both reviewers rechecked the production changes
and found no remaining blocker. Final patch sign-off and publication
identities are recorded separately to avoid a self-referential commit.

## Handoff

The original local tests and this candidate's local checks passed. The
candidate's hosted session API, Rust acquisition, native bootstrap,
tooling, Core and Desktop remain **NOT RUN**. Public release remains
**UNQUALIFIED**. Keep main at its registration commit. Do not reuse
either previous dispatch authorization.

Verify the published SHA of `ci/f1text-hosted-core` and its reviewed
workflow blob before requesting one attempt through registered workflow
`460990057`. Use the branch ref with that full SHA as `approved_sha`.
The publication receipt and handoff provide the exact command after
the commit exists. A changed image or pair requires review before
another qualification.
