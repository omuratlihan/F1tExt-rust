# Phase 2D.1 · Windows bootstrap diagnostics

December 20, 2026 · [CI contract](ci/local-draft-contract.md) · [Phase 2D preparation](phase2d-windows-core-ci.md)

## Evidence and scope

[PR #1](https://github.com/omuratlihan/F1tExt-rust/pull/1) added exactly
`.github/workflows/windows-core.yml` to main. The registration merge
`dc7ec5376f88700c833181c43313fe590f360c64` and the first candidate
`9754423dca043495f585cb1598de57e92e0b71ad` (S0) share workflow blob
`5df3c4ce1bb6810c84343711df66d381aea80d6c`. Main contains the registration
only. This change stays on `ci/f1text-hosted-core`.

[Run 50576283271](https://github.com/omuratlihan/F1tExt-rust/actions/runs/50576283271)
used S0 for the event, workflow and checkout. Attempt 1 ran on
`windows-2025-vs2026` image `20261213.340.1` with PowerShell 7.6.11.
[Job 156059310041](https://github.com/omuratlihan/F1tExt-rust/actions/runs/50576283271/job/156059310041)
verified checkout and failed step 4 with exit 1. Tooling and Core were
skipped. No hosted executable was produced.

| Finding | Basis |
| --- | --- |
| Confirmed loss of diagnostics | The S0 shell sent all bootstrap streams to a disposable file. The job log and attempt archive agree. The last useful output was the checkout SHA. |
| Confirmed early gap | S0 loaded helpers and called `Set-HostedPaths` before the catch that wrote a summary. A failing summary write could also obscure the original exception. |
| Local reproduction | An isolated detached S0 checkout with spaces, a synthetic dispatch and an intentionally occupied vcpkg directory exercised the real Windows profile, session query and directory creation. Exit 1 reached the shell. Only the checkout line appeared on stdout. The private log identified the collision and the summary named the directory stage. No acquisition ran. |
| Unresolved hypothesis | An import, environment check or other preparation failure could have produced this shell status. No available hosted record identifies the inner operation, exception or native exit. The local collision does not establish the historical cause. |

## Implementation

The manual trigger, required `approved_sha`, operator and checkout checks,
permissions, step bounds and runner profile remain in the
[workflow](../.github/workflows/windows-core.yml). The preparation step
identifies Git checks before any project code. It calls
[prepare.ps1](../tools/ci/prepare.ps1) with `&` and checks its exit immediately.
The launcher reports its own loading and log initialization, then starts
[bootstrap.ps1](../tools/ci/bootstrap.ps1) in a separate `pwsh -NoProfile -File`
process. A missing launcher or reporter can fail before any file exists.

[Diagnostics](../tools/ci/diagnostics.ps1) use fixed names and descriptions.
The launcher keeps unmarked child output private. A per-invocation marker
separates progress from other streams. Only bounded, single-line records
with a restricted character set can reach the log, error annotation or
summary. No raw child line, argument list, exception text or environment
dump is copied. For a failed acquisition, inspect at most 8,192 characters
per stream, stderr first. Report a fixed matching description when available.
Matches classify output and can be incomplete. Unknown errors retain the
exception class or fallback category, script location when known and an
error code when available. The last stage and the original failure survive
secondary summary errors.

The launcher rechecks Git before invoking the existing receipt gate.
Tool output cannot qualify a run. A missing completion marker, incomplete
log or mismatched receipt fails the step. Detailed local diagnostics and
the original failed-run evidence stay private.

[GitHub's PowerShell shell](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax)
sets the error preference to Stop and checks the last exit code.
[PowerShell invocation semantics](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_automatic_variables?view=powershell-7.6#lastexitcode)
matter here. In the local 7.6.11 probe a script that exited 23 returned 23
through `-File`. The Actions-style `-Command` with a dot-sourced wrapper
returned 1. A prior native exit does not describe a dot-sourced helper.
The launcher checks its actual child and returns an explicit status.
Acquisition commands keep their original process records. An exception
before process launch has no native exit.

## Local validation

The following are actual console lines from controlled failures. The
native example printed PASS, wrote a synthetic resolver error to stderr
and exited 23. The acquisition process, child PowerShell and preparation
script have separate results.

```text
setup fail rustup.install RuntimeException at scripts/lib/common.ps1 line=183 HRESULT=-2146233087 child-exit=23 stderr matched DNS resolution failed
setup pwsh bootstrap.ps1 exit=1 log=written
```

The directory test reported the following annotation.

```text
::error::setup fail vcpkg.directory IOException at scripts/lib/common.ps1 line=45 task directory already exists log=written prepare-exit=1
```

[The process probes](../tools/ci/test-diagnostics.ps1) run a fixed wrapper
in paths with spaces. They never execute YAML as code. Temporary copies
replace external discovery, session, acquisition and Git responses. The
probes exercise real PowerShell processes, the production command runner,
structured receipts, sealed import, final gate and rendered console. The
success case preserves eight command records despite harmless stderr and
a stale prior exit of 49. A second eight-command case changes a profile
between sealing and verification. Its gate refuses to proceed. The other
cases cover loading, parameter binding, directories, API failure, missing
and empty logs, secondary summary failure, silent children, typed errors,
redaction and workflow-command injection. These are local simulations.

Earlier probes exposed a localized parameter error, the shell exit-code
distinction and an unordered test double. The final Rust profile double
preserves key order across processes, as production does. The production
receipt comparison is unchanged. The first controlled S0 failure used
the actual installed local Windows tools and session API. It stopped
before acquisition. No live provider, global installation, native rebuild
or Desktop campaign was needed.

[verify-draft.ps1](../tools/ci/verify-draft.ps1) pins the new preparation
literal and both added helpers. [test-draft.ps1](../tools/ci/test-draft.ps1)
keeps the setup-path mutation and tests both new helper pins. The existing
[test-hosted.ps1](../tools/ci/test-hosted.ps1) Windows double now supplies
the three version fields read by progress reporting. The workflow contract,
verification matrix and roadmap record registration and the failed run.

| Local command | Exit | Result |
| --- | --- | --- |
| `& "$tools/actionlint.exe" -verbose -no-color .github/workflows/windows-core.yml` | 0 | One workflow, no errors. Optional ShellCheck and Pyflakes unavailable. |
| `pwsh -NoProfile -File tools/ci/verify-draft.ps1 -ToolDirectory $tools` | 0 | Parsed YAML and PowerShell, reviewed command and helper digests |
| `pwsh -NoProfile -File tools/ci/test-draft.ps1 -EvidenceRoot $evidence -ToolDirectory $tools` | 0 | 34/34, original 32 plus two mutated helpers |
| `pwsh -NoProfile -File tools/ci/test-diagnostics.ps1 -EvidenceRoot $evidence` | 0 | 22/22, including 21 expected refusals |
| `pwsh -NoProfile -File tools/ci/test-hosted.ps1` | 0 | 54/54 original local boundary controls |
| `pwsh -NoProfile -File scripts/test-verification.ps1` | 0 | 36/36 original tooling controls |
| `git diff --check` and `git diff --cached --quiet` before staging | 0 each | Four new text files also checked separately |

`$tools` contains the verified Phase 2B actionlint 1.7.12 and YamlDotNet
18.1.1 bytes. `$evidence` is a new ignored local directory. The 69 working
inputs matched before and after testing at dirty S0. Their SHA-256 was
`D146A5EC0FFC00648719C27A31DC5AAFE089346FBC672EEB41A4FF9D85F22CED`.
The tested workflow's working-byte SHA-256 was
`CD683D31B2EDABB2691714FC7C9721725BF25CA32681FA90F4974C6B56239419`.
Git comparison accounts for reversible CRLF conversion.

Two independent read-only reviews identified the test double's key order
and ambiguous vcpkg environment stage labels. The fixes separate the
native environment command from path validation and retain the negative
receipt check. Final review and publication identities belong in the
private receipt and handoff.

## Qualification status

**Diagnostics verified; original hosted bootstrap cause still unknown.**

Local Core was NOT RERUN. Changes are confined to the hosted preparation
path, policy checks, probes and documentation. The shared command runner,
toolchain selection, Core execution and all Rust sources and tests are
unchanged. The historical S0 results of 165 debug and 165 release tests
remain associated with the Phase 2D local receipt. The input inventory
now includes three additional CI scripts. No new executable is claimed.

The original hosted bootstrap remains FAIL and its Core result remains
NOT RUN. Successor hosted bootstrap, Core and Desktop are NOT RUN.
Public release is UNQUALIFIED. Keep the registered workflow on main.
A future owner-approved dispatch must select the unchanged successor
branch tip and use that same full SHA as the input, event, workflow and
checkout identity. The previous authorization is exhausted.
