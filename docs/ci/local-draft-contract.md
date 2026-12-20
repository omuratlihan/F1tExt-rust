# Windows Core and tooling · manual candidate

[Workflow](../../.github/workflows/windows-core.yml) · [Phase 2D results](../phase2d-windows-core-ci.md) · [Local verification](../local-verification.md)

The maintained candidate is on `ci/f1text-hosted-core`. [PR #1](https://github.com/omuratlihan/F1tExt-rust/pull/1)
registered this workflow path on main. The first approved run failed during
setup. Its authorization is spent. [Phase 2D.1](../phase2d.1-bootstrap-diagnostics.md)
introduced the diagnostics used in the second run. The second authorization
is also spent. [Phase 2D.3](../phase2d.3-hosted-msvc-compatibility.md)
separates the observed Windows profile. [Phase 2E.A](../phase2ea-integration.md)
records the successful third run. Its authorization is spent. A new run
needs owner approval for its exact SHA. The [Phase 2B draft](https://github.com/omuratlihan/F1tExt-rust/blob/2fb3d5e3ed0041ac082edbdf0bcccb63f945b2f4/docs/ci/drafts/windows-core.draft.yml.txt)
and its [local results](../phase2b-local-ci-draft.md) remain historical.
The old draft path now points here. The two validator filenames are retained.

## Single-run boundary

1. Review the workflow, scripts, application and dependencies together. Record
   the exact approved source **S** and operator out of band. Verify current
   repository rules, access, checks, runner availability and costs. A typed
   comparison value cannot authorize execution. A hostile workflow could
   remove its own checks.
2. [Manual dispatch](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow)
   requires default-branch registration. Verify workflow ID `460990057`,
   the registered path and manual event on main. The [selected branch](https://cli.github.com/manual/gh_workflow_run)
   supplies the workflow version. Verify the approved candidate's blob against
   its own review. The registered blob records the initial version. Select
   `ci/f1text-hosted-core` and supply its exact lowercase 40-hex commit as
   `approved_sha`. Stop on drift or if the ref is unavailable. Do not run main.
3. The only event is `workflow_dispatch`. Its required input crosses an
   environment variable boundary. The first step fails on a different repo,
   ref, workflow path, [event or workflow SHA](https://docs.github.com/en/actions/reference/workflows-and-actions/variables),
   missing run ID, mismatched actors, attempt other than 1, wrong runner class
   or wrong shell. The proposed operator is the existing authenticated
   collaborator who made S. Before loading helper code, compare the actor
   ID and login with both GitHub noreply headers on S. Check that the
   initiating actor is the same account. A mismatch stops execution.
   These checks run after allocation. Verify owner authorization first.
   The only action is [checkout v7.0.1](https://github.com/actions/checkout/blob/3d3c42e5aac5ba805825da76410c181273ba90b1/action.yml)
   pinned at `3d3c42e5aac5ba805825da76410c181273ba90b1`. It uses
   `github.sha`, Node 24, no credential persistence or safe-directory update.
   Permissions are limited to `contents: read`. Checkout cleanup belongs only
   in the disposable workspace. No repository, script or ref input is allowed.
4. The initial tree must be clean including ignored files. HEAD must equal S
   before any project script. Subsequent gates recheck Git, the bootstrap
   receipt and working inputs. The receipt binds event, workflow ref and SHA,
   checkout, run ID, attempt and image. Only a successful first attempt with
   every step and checkout cleanup successful qualifies. A skipped, missing,
   failed, cancelled, timed-out or superseded job cannot pass. Concurrency
   cannot enforce one authorization. Do not queue or rerun another job.
5. One standard `windows-2025` job uses `pwsh` and a 120-minute limit.
   The [step timeouts](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax)
   are 2 / 5 / 45 / 5 / 60 minutes for approval, checkout, setup, tooling and
   Core. Mandatory native exits are checked before consuming output. Detailed
   records stay in job-local logs. Public output is limited to run and source
   identity, prerequisite diagnostics, component versions, digests and results.
   Do not dump environment, credentials, personal paths or raw receipts.

[Preparation diagnostics](../../tools/ci/prepare.ps1) keep private output on
the runner. The ordinary log reports each stage and fixed failure details.
The child command, the invoked script and the outer Actions shell can have
different exit codes. Treat an incomplete receipt or missing log as failure.
A diagnostic match classifies text and cannot prove a remote root cause.

## Dependency contract

[Image 20261213.340.1](https://github.com/actions/runner-images/blob/693a7c7b38612637b096bdd04dd4df230c3a8e7c/images/windows/Windows2025-VS2026-Readme.md)
lists VS Enterprise 18.13.12503.80, SDK 10.0.26100.0, PowerShell 7.6.11
and rustup 1.29.3. The label is mutable. A runtime component version cannot
confirm the compiler. Require one 14.52.37025 toolset after deduplicating
registered and standard on-disk locations. Require SDK 10.0.26100.0,
x64 binaries, headers and static libraries. [Discovery](../../scripts/lib/toolchain.ps1)
requires the following exact file versions. Missing or mixed pairs fail.

| Policy | cl.exe | link.exe | Selection |
| --- | --- | --- | --- |
| `local` | 19.52.37029.0 | 14.52.37029.0 | Normal local entry point |
| `hosted-windows-2025` | 19.52.37032.0 | 14.52.37032.0 | Fixed job policy after runner, Git, operator and dispatch checks |

The hosted pair was observed in [run 2](https://github.com/omuratlihan/F1tExt-rust/actions/runs/50580270225)
and passed [run 50584899425](https://github.com/omuratlihan/F1tExt-rust/actions/runs/50584899425)
for the recorded source only. The job sets `F1TEXT_WINDOWS_PROFILE` as a fixed
assertion. There is no dispatch input for choosing a profile. The Core
child requires `-HostedCore` and independently verifies the current
dispatch and sealed bootstrap and tooling receipts before starting Cargo.
Keep the local shell free of CI markers. There is no fallback between profiles.

[Bootstrap](../../tools/ci/bootstrap.ps1) requires a real, successful
[GetLastInputInfo](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getlastinputinfo)
read before dependency setup. The timestamp is session-specific and may
decrease. Its value grants no reservation. The full tooling command retains
both unreserved and interference refusals. An unavailable API fails the job.
Core itself has no Desktop prerequisite.

- Use empty job-owned Rust, Cargo and vcpkg homes. Install the exact minimal
  Rust 1.100.1 toolchain for `x86_64-pc-windows-msvc` with Clippy and rustfmt.
  [Fetch locked dependencies](https://doc.rust-lang.org/cargo/commands/cargo-fetch.html)
  for this same host and target. Verify metadata offline before native builds.
  Cargo network retries are zero. Checkout has a [three-attempt transport helper](https://github.com/actions/checkout/blob/3d3c42e5aac5ba805825da76410c181273ba90b1/src/retry-helper.ts).
  Rustup, Git and vcpkg may perform internal reads within their command
  deadlines. No failed suite, install, job or workflow is automatically retried.
- Use [vcpkg 1a063e61fef35178469e1f944d9b9cf794e41205](https://github.com/microsoft/vcpkg/tree/1a063e61fef35178469e1f944d9b9cf794e41205)
  with detached HEAD and tree `3cb75150acafeb0723f876a55a6bc07408dbe9f8`.
  Check [tool metadata](https://github.com/microsoft/vcpkg/blob/1a063e61fef35178469e1f944d9b9cf794e41205/scripts/vcpkg-tool-metadata.txt)
  and [2026-11-30 x64 executable](https://github.com/microsoft/vcpkg-tool/releases/tag/2026-11-30)
  SHA-256 `7C4019759E715731E068FE689B91E3C95C0DD2D3E64DA80300C0E90CC3CA565B`
  before invocation. Use built-in ports, source digests and triplets in classic
  mode. Disable metrics, clear the image installation root and reject alternate
  inputs. [Binary sources](https://learn.microsoft.com/en-us/vcpkg/reference/binarycaching)
  are cleared last on both commands. No binary restore, population or global integration.
- Check the actual [vcpkg environment](https://learn.microsoft.com/en-us/vcpkg/users/triplets)
  for the selected VS instance, compiler, linker, SDK tools and include/library
  roots. Require empty installed, package and build trees before install.
  FreeType 2.15.0 with brotli, bzip2, png and zlib uses `x64-windows-static`.
  Require brotli 1.2.1, bzip2 1.0.8#6 with tool, libpng 1.6.59#1, zlib 1.4,
  host `x64-windows` vcpkg-cmake 2026-11-09 and vcpkg-cmake-config 2026-07-21.
  [Receipt checks](../../tools/ci/hosted.ps1) cover the package graph, ABI,
  SPDX and installed bytes, BUILD_INFO, both configurations' CMake caches,
  actual compilation and archive commands and the link commands for tools.
  Core adds C++ compile traces, `-MT`, `+crt-static` and executable identity.
  These checks sample SDK inputs. They cannot establish historical package origin.

The final commands are the existing entry points in separate processes.

```powershell
pwsh -NoProfile -File scripts/test-verification.ps1
pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Core -HostedCore
```

Core uses a fresh target, locked offline Cargo, strict Clippy, formatting,
parallel debug and release tests, release build, whitespace and empty index.
No Desktop, GUI, live provider, package creation, upload, reusable cache,
deployment or release. Synthetic archive controls use disposable test data.
Keep the local Desktop evidence linked only to its original executable.

## Local policy tests

Reuse the two [Phase 2B tools and verified hashes](../phase2b-local-ci-draft.md)
in a read-only tool directory. Supply a new ignored `.local-artifacts/phase2d3-<id>`
directory as `$evidence`. No YAML command is executed by validation.

```powershell
pwsh -NoProfile -File tools/ci/verify-draft.ps1 -ToolDirectory $tools
pwsh -NoProfile -File tools/ci/test-draft.ps1 -ToolDirectory $tools -EvidenceRoot $evidence
pwsh -NoProfile -File tools/ci/test-hosted.ps1
pwsh -NoProfile -File tools/ci/test-diagnostics.ps1 -EvidenceRoot $evidence
```

The structural validator requires the exact parsed shape, reviewed YAML
literal hashes, parsed PowerShell and normalized helper hashes. Review any
changes before updating these identities. The local boundary tests include
controlled failures. They cannot qualify GitHub or a hosted image.
