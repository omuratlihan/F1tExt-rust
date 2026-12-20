# Phase 2D · Windows Core CI candidate

December 20, 2026 · [Workflow](../.github/workflows/windows-core.yml) · [Contract](ci/local-draft-contract.md) · [Roadmap](rust-migration-roadmap.md)

## Scope

The candidate branch is `ci/f1text-hosted-core`. It starts at the verified
[Phase 3 tip](https://github.com/omuratlihan/F1tExt-rust/commit/4d27cd916ed3a3641ed0c03be33a31b94865391a).
Parent `05abdd38a30dc193ed29051158d8a76a4c8d5aa7` and tree
`701d870999299ce8e100f9651eda39658f36c458` matched. Local and remote
tips agreed. The starting index and working tree were clean. The current
authenticated account matched the verified GitHub noreply identity.

The owner authorized preparation, local verification and a normal push of
the reviewed candidate. Registration, PR, integration, dispatch, charges and
release require separate approval. The candidate commit, exact remote ref
observations and publication decision belong in the private receipt and
handoff after this document is committed.

| Changed paths | Purpose |
| --- | --- |
| `.github/workflows/windows-core.yml` | One manual workflow, contents read, one standard Windows job |
| `tools/ci/bootstrap.ps1` and `tools/ci/hosted.ps1` | Fresh prerequisites, provenance and gate checks |
| `scripts/lib/toolchain.ps1` | Deduplicate registered and standard MSVC locations, verify versions before resolving packages |
| `scripts/lib/common.ps1` | Track workflows and CI tools, limit new YAML to the exact workflow path |
| `tools/ci/verify-draft.ps1`, `tools/ci/test-draft.ps1`, `tools/ci/test-hosted.ps1` | Parsed policy, review digests, controls and failure cases |
| `docs/ci/drafts/windows-core.draft.yml.txt` and `docs/ci/local-draft-contract.md` | Retire the draft and document the operative contract |
| This report, `docs/local-verification.md`, `docs/phase1-verification-matrix.md` and `docs/rust-migration-roadmap.md` | Results, local instructions and handoff |

No changes to application or Rust tests, Cargo inputs, CRT, native graphics,
Desktop interaction, packaging or the 36-control local entry point.

## Prerequisites and measurements

The [official image inventory](https://github.com/actions/runner-images/blob/693a7c7b38612637b096bdd04dd4df230c3a8e7c/images/windows/Windows2025-VS2026-Readme.md)
lists Enterprise 2026 in Program Files. The original discovery searched
only Program Files (x86) and the draft validated tool versions after install.
Discovery now runs first and preserves the exact qualified profile. There is
no alternate hosted profile. The image label and VC runtime do not guarantee
the required cl, link or SDK. Fail closed on drift.

Local rehearsal used an empty temporary install, package and build tree,
the pinned detached vcpkg source, verified tool and cached download archives.
The first local Git transfer hit a sandbox pipe error. The next attempt
stopped during compiler detection when CMake could not invoke the Ninja
acquisition helper. A separate short Windows path succeeded. This does not
prove the cause of the earlier path failure. The tool acquired a missing
7zr helper during setup. The rehearsal rebuilt seven packages with binary
sources cleared last. No shared installed tree was changed.

The build produced matching ABI and SPDX evidence for the graph in the
[contract](ci/local-draft-contract.md). The verifier checked 30 hashes for the
triplets, Windows toolchain, ABI files, CMake caches and build logs. It checks
C compilation and archiving in both configurations. The bzip2 tools link only
in release. An initial diagnostic expecting a debug bzip2 executable was
corrected against the actual command logs. Core independently checks the
application's C++ inputs. Its ordinary local command reuses the established
installation. The hosted path starts with new downloads and empty directories.

The existing Windows interop throws on a failed session input query.
Importing the helpers causes no input query. The unreserved control refuses
before opening the input desktop. The interference control requires a genuine
session reading. A prerequisite probe preserves that requirement and fails
early. No headless exception, changed reservation behavior or Desktop repeat
was needed. The 16 Phase 3 groups remain historical for executable
`6833379E2BA874969542B1928637EF6F2FBDF3EA0C209A768FF922A83D155209`
and source digest `3C8C2C7DB65D4276AF26F631E72ACEC250936978AD6AC5805606E27447A6DC47`.

## Registration and first-run proposal

At inspection main was `199da0e311e98fe193295783f24b15e0193e6207`.
Even before this change, Phase 3 was 14 commits and 68 changed paths ahead,
including application logic, graphics and testing. Keep those changes off
main for this registration. After approval create a dedicated registration
branch at the reverified main tip, copy only the reviewed
`.github/workflows/windows-core.yml` blob and use a single-file PR under all
required checks. Recheck that resulting main differs by exactly that file.
Record its real SHA **M**. No candidate history rewrite is required.

[GitHub requires default-branch registration](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow).
Use a single manual UI dispatch after confirming M, the matching workflow
blob and the unchanged candidate **S**. The proposed operator is the
authenticated collaborator whose noreply identity authored and committed S.
Choose **Actions → Windows Core/tooling verification → Run workflow**,
select branch `ci/f1text-hosted-core` and enter S as `approved_sha`.
[The event ref](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#workflow_dispatch)
selects the commit to test. The event, workflow and checkout must all resolve
to S. Never substitute M or a moved tip. Stop if registration, branch choice
or owner authorization is missing.

The first job is limited to 120 minutes. Record its URL, attempt, exact
identities, actual image, versions, acquisition and gate outcomes. Stop on
failure. No automatic retry, alternative runner, upload, deployment, Desktop
or release is authorized. Controls within the job cannot prevent allocation.
The owner must confirm applicable repository rules, Actions access, pinned
action availability and spending boundaries before any dispatch.

## Local results

| Gate | Result |
| --- | --- |
| Local implementation | PASS |
| Candidate publication | Recorded separately with the final commit and remote SHA |
| Default-branch integration | NOT AUTHORIZED / NOT RUN |
| Hosted native bootstrap | NOT RUN |
| Hosted Core | NOT RUN |
| Hosted Desktop | NOT RUN |
| Public release | UNQUALIFIED |

The coordinator used GPT-6.3 Astra Max, Windows Codex CLI 0.179.0 and
PowerShell 7.6.11 in the continuing Phase 3 session. Two independent
read-only GPT-6.3 Astra xhigh reviews covered native provenance and workflow
trust. The first found that competing compiler search roots could precede
the selected paths. The second also identified that risk and requested
operator binding, safer failure diagnostics and exact tooling inventory
checks. Both cleared the fixes before Core. The intended operator restriction
is part of the approval proposal. It cannot prevent allocation or grant
authorization by itself.

The commands below used the verified Phase 2B actionlint 1.7.12 and
YamlDotNet 18.1.1 bytes in `$tools` and a new ignored `$evidence` directory.
The original 21 policy cases ran again. The extra 11 cover the real commands,
cache policy, required input, triggers, actor-independent identity checks,
write permissions and job count. The separate 54 boundary controls cover
dispatch and operator drift, actual profile discovery, simulated compiler
and SDK failures, API errors, directory reuse, package versions, stale
inputs, subprocess failure and fail-fast sequencing. A stub printed PASS and
exited 23. Real Cargo metadata with an empty home and locked offline mode
failed with the expected exit 101. These controlled outcomes cannot qualify
a runner. The early 47-control pilot preceded the review fixes. An interim
policy probe correctly rejected a changed helper digest, invalidating that
development run. Only the settled results below count.

| Final command | Exit | Observations |
| --- | --- | --- |
| `& "$tools/actionlint.exe" -verbose -no-color .github/workflows/windows-core.yml` | 0 | One file, zero diagnostics. Optional ShellCheck and Pyflakes unavailable. Only pwsh is used. |
| `pwsh -NoProfile -File tools/ci/verify-draft.ps1 -ToolDirectory $tools` | 0 | YAML, parsed PowerShell, four command digests, two helper digests and referenced entry points |
| `pwsh -NoProfile -File tools/ci/test-draft.ps1 -EvidenceRoot $evidence -ToolDirectory $tools` | 0 | 32/32, one positive and 31 intended negative outcomes |
| `pwsh -NoProfile -File tools/ci/test-hosted.ps1` | 0 | 54/54 |
| `pwsh -NoProfile -File scripts/test-verification.ps1` | 0 | 36/36, including the real session input guard |
| `pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Core` | 0 | One fresh local target. All seven steps below exited 0. |
| `cargo fmt --all --check` | 0 | Clean |
| `cargo clippy --all-targets --locked --offline -- -D warnings` | 0 | Passed |
| `cargo test --locked --offline` | 0 | 165/165 |
| `cargo test --release --locked --offline` | 0 | 165/165 |
| `cargo build --release --locked --offline -v --message-format=json-render-diagnostics` | 0 | 6,532,608 bytes |
| `git diff --check` and `git diff --cached --quiet` | 0 each | Empty index, five additional untracked text files checked separately |

Zero unexpected failures or ignored cases. The two Rust inventories retained
all 157 original names and eight Phase 3 additions. The tooling check binds
all 36 sorted names. New PowerShell tests do not change Rust counts.

| Identity | SHA-256 |
| --- | --- |
| Workflow, tested working bytes | `35971831F5011AE540459B602A0ECFE4766208FF194FDE8C4C718036A891DE0B` |
| 66 working verification inputs | `0B92BFD0E9B56AF2959CA80A69573CE4CF54C9A46E1B3B4D9151079DEBDD5853` |
| Local Core receipt | `C5D1DAC9FF520CB02F994A4C1C557ED489E11C7E96FF4A8AC7431A3A4299A3B7` |
| Local release executable | `272E87CC4C4A3462808B0EB6D0469E133FCF8B7EC6848479DDFA068BA8674FA4` |

The receipt belongs to the dirty checkout at the Phase 3 parent, with target
`target/qcb74a81ad95c`. It includes the workflow and all five files in
`tools/ci`. Eight inputs were new or changed. Documentation is separate.
Compare committed blobs using reversible line-ending normalization and
retain the original working hashes. The new executable has no Desktop
qualification. No live client or provider request was made.
