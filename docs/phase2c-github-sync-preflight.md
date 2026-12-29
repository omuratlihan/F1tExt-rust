# Phase 2C · GitHub synchronization and CI activation preflight

December 20, 2026 · [Roadmap](rust-migration-roadmap.md) · [Verification matrix](phase1-verification-matrix.md)

**Synchronization passed.** On December 20 the [remote integration branch](https://github.com/omuratlihan/F1tExt-rust/tree/2fb3d5e3ed0041ac082edbdf0bcccb63f945b2f4)
and local branch both reached [`2fb3d5e3ed0041ac082edbdf0bcccb63f945b2f4`](https://github.com/omuratlihan/F1tExt-rust/commit/2fb3d5e3ed0041ac082edbdf0bcccb63f945b2f4).
The initial December 20 review cleared the content but blocked publication
under the explicit hold. Automatic integration activity could not be ruled
out. Later that day the user accepted that possibility and authorized one
normal integration-branch push. The three Phase 2C documents were outside
that push. No PR, merge, manual dispatch, settings change, paid usage
authorization or release occurred.

**Subsequent owner authorization.** Verified development branches may be
pushed normally within the scope of the applicable handoff. Phase 3 allows
one reviewed branch after local acceptance and publication checks. The
integration branch and main stay untouched. Hosted qualification, workflow
activation and releases require separate authorization.

| Gate | Decision | Evidence boundary |
| --- | --- | --- |
| Phase 2B checkpoint | PASS | Seven verified paths, clean index and worktree before this report |
| Outgoing content and identity | PASS | Both independent reviews cleared the local candidate |
| Publication review | PASS | Both reviewers cleared this exact refspec under the revised authorization. Live checks matched |
| Remote synchronization | PASS | One branch created. Git and GitHub independently confirmed the reviewed SHA |
| CI activation preflight | COMPLETE | Plan only. Activation remains blocked |
| Local Core, Desktop and package | Historical PASS | Phase 2A inputs and executable only. Integrity rechecked, no rerun |
| Hosted native bootstrap | NOT RUN | No clean runner measured |
| Hosted Core | DEFERRED / NOT RUN | No hosted job or executable |
| Hosted Desktop | NOT RUN | Excluded from this job |
| Public release | UNQUALIFIED | No artifact or distribution clearance |

## Checkpoint and identity

The fresh Windows Codex CLI 0.179.0 session recorded GPT-6.3 Astra at Max.
Two independent read-only GPT-6.3 Astra reviewers ran at xhigh. The coordinator
performed all writes and authenticated reads. These are observed session settings.

- Branch `ci/f1text-core-draft`, checkpoint `2fb3d5e3ed0041ac082edbdf0bcccb63f945b2f4`.
- Subject `ci: document and validate inert Windows Core workflow draft`.
- Parent `4e3d85a4d8215e2cafcef24a41f8291a1f164686`, tree of the new checkpoint
  `c5b5907542803c4018e91b27cdc18cf45e2c133a`.
- The original Phase 2A tip `20200c8d1c23d318df28d7572bba38d49e61d3c3`
  had parent `45de2529f7a144bf439bec6f37a15a130f8c6d4f`. Its corrected
  counterpart is the parent above, with corrected parent
  `43ebe05412153a8a1052e98127ce56f04d23cffd`. Both Phase 2A tips have tree
  `83c41c2470785239a8edf29cb8ffb6a880c52b88`.

The initial index had no staged changes. The user specifically authorized the
email correction on the 11 unpublished commits. A local recovery ref was
created and verified first. The [GitHub noreply format](https://docs.github.com/en/account-and-profile/reference/email-addresses-reference)
matched both the authenticated account and GitHub attribution of prior public
commits. All 24 outgoing author and committer headers use that identity.

Raw comparison of each pair preserved every tree, message, name, timestamp,
time zone and commit order. Only email fields and necessary parent IDs differ.
Prior reports retain historical IDs. The complete mapping and original history
stay local. Older development branches and
the default Git identity at the time held private information. The Phase 3
handoff sets the repository-local email to the verified noreply identity.
Check both effective identities and both commit headers each time. Keep
older development branches private.

### Phase 2B delivery

Only these paths were staged. The staged and committed patches had identical
SHA-256 `F62B75506F0123D746803F81805044E14F14BFEF6A27AB0322F440F049BC369B`.
Whitespace, mode, path, parent, tree and blob checks passed.

| Change | Paths |
| --- | --- |
| Modified | `docs/phase1-verification-matrix.md`, `docs/rust-migration-roadmap.md` |
| Added | `docs/ci/drafts/windows-core.draft.yml.txt`, `docs/ci/local-draft-contract.md`, `docs/phase2b-local-ci-draft.md` |
| Added | `tools/ci/test-draft.ps1`, `tools/ci/verify-draft.ps1` |

| Object checked | SHA-256 |
| --- | --- |
| Phase 2B `final/delivery.json`, 7/7 working files | `F0F7F7D2823259ADC06CC8085235C60B13C0CF0F7544526F8513DAC7D97EBF0E` |
| Phase 2B `evidence.json`, 253/253 files | `86AABAFCCFFEF540C9BBEDADB8D54E5CFBB6A53C1A3286A9709DE495F435C562` |
| Draft on Windows, CRLF | `7DD775873D8710418F32609FA1D71102C7B3A79D718D8A78BB06B21836095894` |
| Draft Git blob contents, LF | `66AF75E01DD4D8502B3FD6A48A5B1E30BF66E4FB1737D7F3500F5B10BEAB2D75` |

All seven working files round-trip through LF blobs to their original CRLF
bytes. The [Phase 2B record](phase2b-local-ci-draft.md) matches the recorded
actionlint and structural checks, 21 cases (one exit 0, nineteen exit 1, one
exit 23) and 36 tooling controls. The intentionally failed child is expected.

Rechecked the [Phase 2A chain](phase2a-local-verification-artifacts.md),
including five receipts, 528 evidence files, the 57 unchanged inputs, both
157-test inventories, 16 Desktop groups, 65 child records, 143 images,
the original, candidate and extracted executable bytes, six ZIP entries
and the smoke frame. The first interrupted attempt remains separate.
No build, tool installation, GUI test, visual reapproval or package rerun.
The historical dirty checkout and its receipts cannot qualify a different SHA.

## Remote and publication review

Authenticated reads on December 20 confirmed both effective URLs on the sole
remote `origin` point to [omuratlihan/F1tExt-rust](https://github.com/omuratlihan/F1tExt-rust)
over HTTPS. This public, personal-account repository is neither archived,
disabled, forked nor mirrored. The signed-in collaborator has read, triage and
push access, without maintain or admin rights.

| Before push | Finding |
| --- | --- |
| Git advertisement, targeted fetch and branch API | Only [main](https://github.com/omuratlihan/F1tExt-rust/tree/main), at `199da0e311e98fe193295783f24b15e0193e6207`. Existing tag points to an ancestor |
| Integration branch | `refs/heads/ci/f1text-core-draft` absent. No matching open PR |
| Protection and rules | Main reported unprotected. No visible rulesets or rules for either name. Detailed protection returned 404 |
| Actions | Zero workflows and zero runs listed. No workflow in the remote main tree or any candidate snapshot. Actions and default token policies returned 403 |
| Integrations | Pages off, no deployments listed. Webhooks returned 404, CodeQL default setup 403. One queued Cursor check suite on main with zero check runs. Its app lists push and check-suite events |

A [check suite](https://docs.github.com/en/rest/guides/using-the-rest-api-to-interact-with-checks)
can be created automatically on push. Its presence does not establish execution.
[Default CodeQL](https://docs.github.com/en/code-security/concepts/code-scanning/setup-types)
can run on default or protected branches and qualifying PRs. Restricted reads
leave some owner settings unresolved. The later authorization accepted this
uncertainty for the branch push only. Owner approval is still needed for CI.

The range `199da0e311e98fe193295783f24b15e0193e6207..2fb3d5e3ed0041ac082edbdf0bcccb63f945b2f4`
has 12 linear commits from one author, zero upstream-only commits, 44 trees,
104 new blobs and 63 changed paths. It follows 0.1, 1.1–1.6, 1.7A/B, 1.8,
2A and 2B. The review included the 41 superseded blob versions, every message,
identity and path. No original unpublished commit is reachable from the new tip.

The history reviewer confirmed the mapping and found no former email in any
of the 160 outgoing objects. ID-like samples belong to tests and capture
fixtures. Other matches were loopback examples, standard install locations,
documentation links, relative evidence names and checksums. No apparent secrets,
live account data, private user paths, new screenshots, logs, downloaded tools,
packages, local settings or build outputs were found. Both ignored roots are
absent from every candidate tree. Eight existing PNGs were unchanged.

The GPL-3.0-only project and MIT ImGui notices remain intact. The existing
DX11 backend has viewport and scissor edits. The [173 identifier pairs](phase1.7b-counter-identity-compatibility.md)
have documented sources. No obvious new licensing blocker surfaced in this
source review. Release rights and binary privacy remain separate gates.
The CI reviewer independently verified the inert file, all four command digests
and every snapshot. Both reviewers relied on the coordinator's remote observations.

## Push result and automatic checks

Before publishing, the coordinator rechecked the sealed audit and local edits,
reran the full history scan and compared the object inventory and findings to
the prior review. Both matched exactly. Git integrity and whitespace checks
passed. The authenticated account matched all 24 noreply headers. Both
independent reviewers repeated their checks. The tip, branch, permissions,
repository and remote refs were checked again immediately before writing.

At 01:34:58 UTC on December 20, the one normal push to `origin` exited 0.
The only refspec was
`2fb3d5e3ed0041ac082edbdf0bcccb63f945b2f4:refs/heads/ci/f1text-core-draft`.
Tag following and submodule pushes were disabled. Comparing all advertised
refs before and after showed exactly one addition. The recovery ref and older
branches stayed local. The existing tag and `main` were unchanged.

`git ls-remote` and the authenticated branch API agreed on the full SHA.
The API also confirmed the parent and tree above. GitHub's
[comparison with the December 20 main](https://github.com/omuratlihan/F1tExt-rust/compare/199da0e311e98fe193295783f24b15e0193e6207...2fb3d5e3ed0041ac082edbdf0bcccb63f945b2f4)
reported 12 commits ahead, zero behind and 63 changed paths.

| Automatic activity | GitHub observations after the push |
| --- | --- |
| [Cursor check suite](https://api.github.com/repos/omuratlihan/F1tExt-rust/commits/2fb3d5e3ed0041ac082edbdf0bcccb63f945b2f4/check-suites) | Created for the pushed tip at 01:34:58 UTC. Queued, no conclusion, zero individual check runs |
| [Actions](https://github.com/omuratlihan/F1tExt-rust/actions) | Zero workflows. Zero runs listed repository-wide, for this branch or for the exact commit |
| Commit status | Zero status entries. The aggregate showed `pending` with no reported result |
| Deployment and PR | No deployment for the tip and no matching open PR |

The first authenticated observation ran from 01:35:40 to 01:35:51 UTC.
A second pass from 01:36:54 to 01:37:23 UTC covered all 12 published commits.
The Cursor suite on the tip was the only suite. It remained queued. No
individual check runs or status entries appeared across the range. Both
branch SHAs still matched. These observations cannot exclude later or
off-platform activity. An empty suite cannot qualify CI.

## Owner checklist for future activation

1. **Review policy and cost.** Confirm Actions availability, allowed actions,
   token restrictions, [installed apps](https://docs.github.com/en/apps/using-github-apps/reviewing-and-modifying-installed-github-apps),
   hooks, scanning, protected branches and billing boundaries. Require a
   separate decision for writes outside an authorized development push.
2. **Approve integration.** Approve the changes below,
   trusted operator, network sources, log exposure, protection, billing scope,
   PR and default-branch integration separately. [Manual dispatch](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow)
   requires the workflow on the default branch and write access. A feature-only
   copy is insufficient. Use an owner-reviewed PR into `main` under all required
   checks. Never change the default branch or push to it directly.
3. **Authorize one qualification.** After integration,
   freeze and independently review the actual main commit, workflow, source,
   dependencies and dispatch ref together. Record that full SHA and operator
   out of band. Recheck both tips immediately before one manual dispatch.
   Any drift cancels the plan. No further run is preapproved.

## Required changes before activation

The [draft](ci/drafts/windows-core.draft.yml.txt) remains outside
`.github/workflows`. The following file changes are proposals only.
Official links and image observations in this report were checked December 20, 2026.

### 1. Resolve tool discovery before dependency downloads or compilation

The [image index](https://github.com/actions/runner-images/blob/693a7c7b38612637b096bdd04dd4df230c3a8e7c/README.md)
links `windows-2025` to the [VS 2026 inventory](https://github.com/actions/runner-images/blob/693a7c7b38612637b096bdd04dd4df230c3a8e7c/images/windows/Windows2025-VS2026-Readme.md).
Image `20261213.340.1` lists Enterprise `18.13.12503.80` under Program Files,
SDK `10.0.26100.0`, PowerShell `7.6.11`, Rust/Cargo `1.100.1`, rustup `1.29.3`,
Clippy `0.1.100` and rustfmt `1.11.0`. The [transition notice](https://github.com/actions/runner-images/issues/15373)
announces VS 2027 and VS 2026 label deprecation. The inventory still identifies
VS 2026. Neither that label nor runtime `14.52.37029` guarantees the toolset.

[Get-NativeProfile](../scripts/lib/toolchain.ps1) requires exactly one
`Program Files (x86)/Microsoft Visual Studio/*/*/VC/Tools/MSVC/14.52.37025`
with `bin/Hostx64/x64/cl.exe` and SDK `10.0.26100.0`. The local profile again
matched compiler `19.52.37029.0`, linker `14.52.37029.0` and the exact Rust
release via the installed stable alias. The draft checks native identity
**after** installing ports. An Enterprise installation under the documented
root alone would fail this search.

Propose a separately tested discovery function in `scripts/lib/toolchain.ps1`
that runs before package setup. Enumerate [registered VC installations](https://github.com/microsoft/vswhere/wiki/Find-VC)
and approved on-disk roots, deduplicate canonical paths and reject missing,
ambiguous or mismatched tools. Retain the exact toolset, compiler, linker,
x64 host, SDK, library, header and hash checks. Extending accepted roots needs
owner review and positive, absent, ambiguous and wrong-version tests. If no
standard image can supply the pins, defer until one can or separately approve
a new qualified baseline with its full affected local gates. No fallback,
unreviewed installer or runner substitution.

### 2. Gate the Windows session and fresh native build

- The [36 controls](../scripts/test-verification.ps1) compile
  [Window.cs](../scripts/lib/Window.cs). The unreserved case rejects before
  opening an input desktop. The interference case sets `inputStamp=-1` and
  calls [Assert-Idle](../scripts/lib/interaction.ps1). A genuine differing
  timestamp produces the expected `BLOCKED` rejection. A failed
  [GetLastInputInfo](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getlastinputinfo)
  read throws `idle check`, fails the control and yields a nonzero wrapper exit.
  It is session-specific. Nothing proves it works on this runner. Probe the real
  call without printing input data before setup. No window, focus, click or
  capture is required by these controls. If unavailable, stop. A separate
  test-split proposal must retain the real interference control, all 36 local
  controls and full reserved Desktop coverage before any hosted subset is approved.
- In the draft's setup block create empty job-local Cargo and vcpkg roots.
  Reject competing tool overrides, global integration leaks, overlays, alternate
  registries and shared installs. Confirm Rust host, exact releases and components
  with auto-install off. Use locked fetch for `x86_64-pc-windows-msvc`.
  The [image build script](https://github.com/actions/runner-images/blob/main/images/windows/scripts/build/Install-Vcpkg.ps1)
  illustrates why a preinstalled vcpkg must be excluded.
- Recheck detached, clean [vcpkg revision](https://github.com/microsoft/vcpkg/tree/1a063e61fef35178469e1f944d9b9cf794e41205)
  `1a063e61fef35178469e1f944d9b9cf794e41205`, built-in port trees, patches,
  source hashes and triplet. The GitHub commit API and local checkout agree
  on tree `3cb75150acafeb0723f876a55a6bc07408dbe9f8`.
  Verify the [2026-11-30 tool](https://github.com/microsoft/vcpkg-tool/releases/tag/2026-11-30)
  against the release asset SHA-256
  `7C4019759E715731E068FE689B91E3C95C0DD2D3E64DA80300C0E90CC3CA565B`
  before invocation by full path. [Classic install](https://learn.microsoft.com/en-us/vcpkg/commands/install)
  must use `freetype[brotli,bzip2,png,zlib]:x64-windows-static`, host
  `x64-windows`, metrics off and [`--binarysource=clear` last](https://learn.microsoft.com/en-us/vcpkg/reference/binarycaching).
- Check the entire graph and reject unexpected ports or features. The pinned
  manifests and local records agree on FreeType 2.15.0, brotli 1.2.1,
  bzip2 1.0.8#6 with tool, libpng 1.6.59#1, zlib 1.4, vcpkg-cmake 2026-11-09
  and vcpkg-cmake-config 2026-07-21. Historical package origin remains unknown.
  The current draft prints transitive versions and checks C and resource compiler
  paths. Require positive evidence of fresh builds, [toolset selection](https://learn.microsoft.com/en-us/vcpkg/users/triplets),
  actual C/C++ as applicable, linker, SDK headers and libraries in debug and
  release, static CRT and libraries, features, ABI records, SPDX, owned files and
  installed hashes. Validate these on the runner before its temporary logs expire.

### 3. Validate trust and failure behavior

Update the inert draft, [contract](ci/local-draft-contract.md),
[validator](../tools/ci/verify-draft.ps1) and [cases](../tools/ci/test-draft.ps1)
under a separate commission. Only after approval should the reviewed workflow
be placed at `.github/workflows/windows-core.yml`. Keep one authoritative active
file. Validate its exact bytes and reviewed differences from the inert text.

- Keep only `workflow_dispatch`, one standard Windows job, explicit `pwsh`,
  `contents: read`, no job override, secrets, OIDC, cache use, uploads, deployment,
  self-hosting or larger runner. Review [`cache-mode: none`](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax#cache-mode)
  with lint and policy support to deny restore and save. No persisted credentials.
  Keep [checkout](https://github.com/actions/checkout/blob/3d3c42e5aac5ba805825da76410c181273ba90b1/action.yml)
  pinned at `3d3c42e5aac5ba805825da76410c181273ba90b1` with Node 24,
  `ref: ${{ github.sha }}`, `persist-credentials: false` and `set-safe-directory: false`.
- Restrict dispatch and rerun authority before allocation. The draft compares
  revisions but does not authenticate the approval. Enforce the approved repo,
  workflow path, manual event, exact ref, [operator and initiating actor](https://docs.github.com/en/actions/reference/workflows-and-actions/contexts)
  and first attempt. Require the lowercase 40-hex `approved_sha` to equal
  [`GITHUB_SHA` and `GITHUB_WORKFLOW_SHA`](https://docs.github.com/en/actions/reference/workflows-and-actions/variables).
  Verify clean matching HEAD after checkout, before Core and at completion.
  Concurrency group `f1text-windows-core` with cancellation off still permits
  queued work. Neither that group nor a typed SHA grants permission.
- No automatic rerun of a workflow, job, step or failed gate. The pinned action's
  [fetch code](https://github.com/actions/checkout/blob/3d3c42e5aac5ba805825da76410c181273ba90b1/src/git-command-manager.ts)
  uses a [three-attempt helper](https://github.com/actions/checkout/blob/3d3c42e5aac5ba805825da76410c181273ba90b1/src/retry-helper.ts).
  [Cargo network retries](https://doc.rust-lang.org/cargo/reference/config.html#netretry)
  also default to three. Document the transport boundary with the owner before
  activation. Disable configurable retries for the trial, including
  `CARGO_NET_RETRY=0` during locked fetch. If even internal fetch
  retries are prohibited, keep activation blocked until compliant pinned tooling
  is approved. Never retry a failed qualification automatically.
- Preserve immediate native exit handling and private temporary logs. Emit only
  allowlisted, validated summaries, including failure stages. Review checkout
  and exception output for leaks. A suppressed failure, missing receipt, timeout,
  cancellation, superseded attempt, neutral result or [skipped job](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-jobs-with-conditions)
  cannot pass. Require each step, cleanup and the job to succeed.
- The validator currently requires the inert header, exact keys, step sequence
  and four literal digests. The test harness reads the inert path and uses a
  dedicated ignored test root. Review all changed commands before changing hashes.
  Add explicit active-path, parity, actor, drift, retry, cache, toolchain and
  failure cases. Repeat direct actionlint, structural policy, all 21 existing
  cases and additions on the proposed files. Rerun all 36 tooling controls and
  affected Core and local acceptance gates for changed scripts or inputs.

## One future qualification run

[GitHub billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions)
makes standard hosted runners free for this public repository. The collaborator's
Pro plan supplies no owner authorization. If visibility becomes private, stop
until the owner confirms remaining included compute, concurrent usage headroom
and enforceable spending limits preventing paid overage. No private billing
records were accessed. Neither a date nor a subscription authorizes execution.

After all three owner decisions, select `windows-core.yml` on reviewed `main`
and dispatch once with the approved post-integration SHA. Use the existing
[workflow limits](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax)
of 120 minutes total and 2 / 5 / 45 / 5 / 60 minutes for approval, checkout,
setup including prerequisite probes, tooling and Core respectively.

| Order | Evidence required from that attempt |
| --- | --- |
| 1. Identity and environment | Run URL and attempt, event and workflow revisions, operator approval, actual image and version, free space, Node, shell, Git, Rust, exact MSVC/SDK selection and successful session query |
| 2. Isolated dependencies | Fresh compiler and package evidence above, locked dependencies, no binary restores. Fail before Core on drift |
| 3. `pwsh -NoProfile -File scripts/test-verification.ps1` | Exit 0 and complete 36-control receipt with expected synthetic rejections |
| 4. `pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Core` | Fresh target, formatting, strict all-target Clippy, locked offline debug/release tests and release build, reviewed test inventory, whitespace and empty index, unchanged inputs, static linkage with `+crt-static` and `-MT`, executable hash |

Stop on the first failure. Retain a sanitized run summary and full revision
links. Detailed evidence and the binary remain disposable. A new executable
requires its own reserved interactive Desktop and artifact chain for any such
claim. No Desktop, package, upload or release belongs in this job.

**Next local milestone** is [Phase 3](rust-migration-roadmap.md#3-separate-the-smallest-shared-core).
Use a fresh Windows session, GPT-6.3 Astra Max if available, with two independent
read-only xhigh reviews for worker lifecycle and regression isolation. Preserve
the ImGui frontend and keep development and qualification local.
