# Phase 2B · Inert local Windows CI draft

December 20, 2026 · [Contract and activation handoff](ci/local-draft-contract.md) · [YAML draft](ci/drafts/windows-core.draft.yml.txt)

| Gate | Disposition | Scope |
| --- | --- | --- |
| Inert draft and static policy | PASS locally | One explicit file, 1 positive and 20 negative cases. No activation. |
| Phase 2A application, Core and Desktop | Historical PASS, NOT RERUN | Original dirty source and qualified executable only. Both 157-test profiles and 16 Desktop groups belong to Phase 2A. |
| Phase 2A candidate and extracted startup | Historical PASS, NOT RERUN | Private executable and ZIP below. Bytes rechecked without launching them. |
| Tooling controls | PASS locally | New isolated 36/36 on the checkpoint, separate from Rust tests. |
| Hosted Core and native bootstrap | NOT RUN / DEFERRED | Image and compiler compatibility unresolved. No clean-runner claim. |
| Hosted Desktop | NOT RUN, excluded | No interactive capability assumed. |
| Public release and path/privacy clearance | UNQUALIFIED | The private executable may contain build paths and debug references. |

## Checkpoint and historical chain

Fresh Windows Codex thread, CLI 0.179.0, PowerShell 7.6.11. The current
turn record identifies the coordinator as GPT-6.3 Astra at Max. Two independent
read-only GPT-6.3 Astra reviewers ran at xhigh for provenance and workflow
boundaries. See `model-metadata.json` for observed session settings.

The original branch was `build/f1text-local-verification` at
`45de2529f7a144bf439bec6f37a15a130f8c6d4f`, parent
`492dbcc0c3d117173e049ae9fce6a1d6ea5ec368`. Empty index, 3 modifications
and 17 additions. Before staging, the read-only handoff check compared the
recorded checkout, sealed inventories, chain links, Core step and test
records, native and Rust profiles, 143 PNG records, 65 child records, all
six ZIP members and the original, candidate and extracted executables.
The interrupted attempt's 428 files remain separate. This checked integrity
without repeating the historical visual or runtime observations.

The only commit was `20200c8d1c23d318df28d7572bba38d49e61d3c3`, direct child
of `45de2529f7a144bf439bec6f37a15a130f8c6d4f`, tree
`83c41c2470785239a8edf29cb8ffb6a880c52b88`.
Subject `build: add repeatable local verification and artifact provenance`.
The delivery manifest alone selected the 20 files. Reviewed the full patch,
ran `git diff --cached --check` (0) and matched the committed patch and blobs
against the index. The local branch `ci/f1text-core-draft` starts there.
Phase 2B remains unstaged and uncommitted. No active workflow directory,
tracked GitHub settings or promotion mechanism was found. No application,
test, Cargo, native, toolchain or Phase 2A script changes in this phase.

Private audit root `.local-artifacts/phase2b-d5c8d47cf6f5/`. See
`verify-handoff.ps1`, `handoff.log`, `staged.patch`, `map.py`, `checkpoint.log`
and `checkpoint.json`. The latter binds tested and delivery working SHA-256
values to Git object IDs, blob SHA-256 values and line ending conversions.
The first audit assertion assumed 60 distinct paths and stopped before commit.
The sets overlap in 16 paths, giving 61. The corrected comparison found 60
reversible CRLF-to-LF conversions and one identity (`src/palette.rs`).
The historical receipts still refer to the dirty parent. A new HEAD, branch
or changed status cannot pass their original checkout match. The new draft
and validation tools live outside the 57 input paths.

| Identity | SHA-256 |
| --- | --- |
| Original 57 inputs | `C5A88DF705C1C1AEFB283C2762C9642A5D9D30B7A4647B86ABAC3A6ABA2472EE` |
| Original 20-file delivery | `CD5BA97D4A6E10546B2F217E62736FFA63C39D5393970AEEEF367BEE04965941` |
| Original combined seal | `FBBBC6DA1C2949F132EB2252282A7374FBEA2530F2C6DB57EFB7A92E5A0077D3` |
| Private executable | `ED7EFD1F3452484057EFA22DF96C7B34180DF8F74B0A577D76412C8F2BBFF939` |
| Private archive | `071CBDD0F494D181C8DCC12000644F71828E0EF1920A3E20734D45627B927E88` |
| Staged and committed patch | `2A0EBA7438481C0B14BF73361B29E8E20AC49BB38024A697F5F9F5A3003AE937` |
| Checkpoint mapping | `D9E70B32309C21C45D9503DA45E9B7E9128EEBED17AD37B98AE99D0271E77DBE` |

The [Phase 2A report](phase2a-local-verification-artifacts.md) identifies
each run. Use `.local-artifacts/phase2a-audit/closure-ad0db7fe98/` for
the original delivery and seals. No original record was rewritten.

## New local checks

The logs below are relative to the private audit root. The first local
clone attempt was blocked by a sandbox signal-pipe error. The permitted
local-only retry used a separate directory, no hardlinks and no network.
In `controls/`, `pwsh -NoProfile -File scripts/test-verification.ps1` exited 0.
See `tooling-02.log` and `controls/.local-artifacts/tooling-e443bf55aaaf49c295118f92e2f7f696/`.
Receipt SHA-256 `6FC1861A29F2809091EF57B6A935911A4ACB8AE19120D8A47D167DC55F143168`.
Its clean source digest matched the original 57 input bytes. The deliberate
failed control is expected. No Core build, GUI driver or bootstrap was run.

```powershell
$d = '.local-artifacts/phase2b-d5c8d47cf6f5'
& "$d/tools/actionlint.exe" -verbose -no-color docs/ci/drafts/windows-core.draft.yml.txt
pwsh -NoProfile -File tools/ci/verify-draft.ps1 -ToolDirectory "$d/tools" -Draft docs/ci/drafts/windows-core.draft.yml.txt
pwsh -NoProfile -File tools/ci/test-draft.ps1 -EvidenceRoot $d
```

All three exited 0. `actionlint-02.log` names the draft, with zero parse or
workflow diagnostics. Optional ShellCheck and Pyflakes were unavailable.
The only shell is PowerShell. `policy-02.log` covers YamlDotNet's representation
model, exact allowed keys and values, ordered steps, reviewed run-block
digests, PowerShell AST parsing and referenced script and parameter checks.
No YAML run block was executed. A direct malformed-file lint returned 1 at
line 12 (`actionlint-malformed.log`).

`cases-02.log` and `cases-ce4eb238dece4f97873dda4ec5bdca76/results.json`
record a valid copy (0), 19 rejections (1 each) and a process probe (23).
They cover missing and malformed input, duplicate keys and anchors, trigger,
permissions, checkout, runner, timeout, export, All, skipped and suppressed
gates, omitted and invalid commands and an absent validator. The stub used
the validation function's actual child boundary. Its three arguments, including
one path with spaces, Unicode and an ampersand, survived intact. It printed
PASS and exited 23, preserved across logging. It simulates no GitHub behavior.
Disposable cases normalize line endings to LF. The explicit direct lint and
policy check used the delivered CRLF file. Earlier runs and the smaller
17-negative pilot are separate.

| Tested working bytes | SHA-256 |
| --- | --- |
| Draft | `7DD775873D8710418F32609FA1D71102C7B3A79D718D8A78BB06B21836095894` |
| verify-draft.ps1 | `E66DCB2A02EDB4EE12917D45C3A73B64F6E5EBE71AA26CB4839515B2196296E5` |
| test-draft.ps1 | `D0FD287D11433DEDBBB01F6869F4CE5F592996895E95C2FAEFE5DCEFE056DEDD` |

The [actionlint release](https://github.com/rhysd/actionlint/releases/tag/v1.7.12)
API digest and checksum list agreed on the Windows amd64 ZIP
`6E7241B51E6817EA6A047693D8E6FED13B31819C9A0DD6C5A726E1592D22F6E9`.
The executable reports 1.7.12, SHA-256
`54CA21BE3DE4C7CFA26914AA8B61BD76BF573EF3CAAC5F80D110558CDF241718`.
[YamlDotNet 18.1.1](https://www.nuget.org/packages/YamlDotNet/18.1.1) lists
source `2ed3325a9869c5b7109b7dda0cb17fe4294abbaa`. Its NuGet package matched
catalog SHA-512 (base64)
`suWCvm38cTizu83ZwCAcDFYV8oc9MJn3SelzGSyWVafMm7DvPvZ3RKj4w8hkorwN0mxgRyGBOcGVctWeMfkbOw==`.
The net10.0 DLL SHA-256 is
`3316B41A0D2717B593774FF04FC0A42E538BEF8E3DBD7B15D22C174A1037481B`.
See `verification.log`, `tools/` and `registry-trees.log`. The verified
Microsoft release digest matches the historical vcpkg tool. The origin of
the installed native packages is still unknown.

## Review and handoff

**Phase 2B COMPLETE for the inert local draft.** Both independent reviewers
approved this scope. Provenance review confirmed the checkpoint mapping,
upstream identities, six archive entries and command digests. Boundary review
confirmed the SHA gate, permissions, native exit handling, tool results and
the five historical receipts with 528 evidence files. Both identified the
session input query as a future prerequisite. The contract records that gap.
The invalid path case trips the command digest. The positive validator
separately parses the real files and checks the Core parameter.

See `final.log` and `final/delivery.json` for the seven delivered files.
The tracked diff and empty-index checks returned 0. The five new-file
no-index checks each returned 1 for additions, with no diagnostics. Text,
local link and PowerShell parser checks passed. The 57 historical inputs
still match. Of the 20 checkpointed files, only the roadmap and matrix
have subsequent edits.

The [contract](ci/local-draft-contract.md) records the source checks, manual
event, token scope, isolated bootstrap and **future activation blocker**.
The runner index points to the VS 2026 inventory, while a Microsoft/GitHub
transition notice announces VS 2027. Neither establishes the required MSVC
directory. The older Windows 2025 VS 2022 inventory is inapplicable.
Static success cannot qualify this runner or any hosted executable.

Keep development local until explicit reauthorization, even after January 1,
2027. No push, PR, dispatch, runner, replacement service, publication or
Phase 2B commit. The next separate local commission can isolate
[Stats worker coordination](rust-migration-roadmap.md#3-separate-the-smallest-shared-core)
and test stale results, reconnect and shutdown without beginning GUI migration.
