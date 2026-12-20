# Windows Core/tooling verification · NOT ACTIVATED

[Draft](drafts/windows-core.draft.yml.txt) · [Local results](../phase2b-local-ci-draft.md) · [Phase 2A gates](../local-verification.md)

This is YAML stored as text outside `.github/workflows`. The extra suffix also
keeps the untracked file compatible with Core's existing new-file allowlist.
Nothing promotes or executes it. **Local only until explicit owner authorization**,
including after January 1, 2027. No remote writes, runner, replacement cloud CI,
paid capacity, publication, protection changes or skipped checks.

## Trust and result

1. A future authorized operator reviews the exact workflow and source tree together,
   including all code run by dependencies, then records the approved commit out of band.
   Restrict dispatch to that trusted, fixed revision. A moving ref or a typed SHA
   cannot confer authority. A hostile workflow could remove its own checks.
   [Manual dispatch](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/manually-run-a-workflow)
   requires the workflow on the default branch. Separately vet the version selected
   by the dispatch ref. Reject any drift before dispatch.
2. The sole event is `workflow_dispatch`. Its one required string is a comparison
   value, passed through `env`. Require 40 lowercase hex characters equal to both
   [event and workflow SHAs](https://docs.github.com/en/actions/reference/workflows-and-actions/variables).
   Check out only `github.sha` in the event repository. Require a clean tree and
   matching Git HEAD before setup and again before Core. Record HEAD in the log
   and preserve Core's before/after identity in the private run directory.
3. The only action is [actions/checkout v7.0.1](https://github.com/actions/checkout/releases/tag/v7.0.1)
   at [3d3c42e5aac5ba805825da76410c181273ba90b1](https://github.com/actions/checkout/commit/3d3c42e5aac5ba805825da76410c181273ba90b1).
   Reviewed the official release, verified commit metadata, [inputs and Node 24 runtime](https://github.com/actions/checkout/blob/3d3c42e5aac5ba805825da76410c181273ba90b1/action.yml),
   SHA handling and credential removal. Use only the built-in token with
   `contents: read`, no job override, credential persistence, safe-directory update,
   secrets or OIDC. Checkout cleanup belongs exclusively in a disposable hosted
   workspace. Never simulate it here. See [secure use](https://docs.github.com/en/actions/reference/security/secure-use).
4. One `windows-2025` job, explicit `pwsh`, one concurrency group, no cancellation
   of an active run by a newer one. Timeouts in minutes are 120 overall and
   2/5/45/5/60 for approval, checkout, setup, tooling and Core. Require every
   step and the whole job to succeed. A [skipped job](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-jobs-with-conditions)
   can appear successful. No conditional gate, fallback, aggregate or retry.
   Missing, skipped, failed, timed out, superseded and cancelled attempts are
   nonpassing even if a local receipt survived.
5. Run these two commands in order. Each step redirects all child output to
   a private job-temporary log and immediately exits with the native status.
   [Workflow shell behavior](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-syntax),
   [PowerShell exit codes](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_automatic_variables?view=powershell-7.6#lastexitcode)
   and [redirection](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.core/about/about_redirection?view=powershell-7.6)
   apply. The tooling controls deliberately include a failed synthetic attempt.
   Core owns the locked offline gates and the build record.

```powershell
pwsh -NoProfile -File scripts/test-verification.ps1
pwsh -NoProfile -File scripts/verify-local.ps1 -Suite Core
```

**Desktop NOT RUN.** No GUI, application launch, real service, reusable cache,
upload, ZIP, follow-up job, attestation or release. Tooling uses disposable stubs
and synthetic archives. Its interference control reads the current session's
[GetLastInputInfo](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getlastinputinfo).
Confirm that this read succeeds on the selected image. It drives no windows
and cannot qualify Desktop. Core's private build stays on the disposable machine.
Limit output to commit, image, versions, approved package data and statuses.
Keep detailed logs, receipts, paths, environment and binaries private. Job-local
files disappear with the runner. Preserve the original local evidence separately.
An older Desktop pass cannot transfer to another binary or evidence chain.

## Future prerequisites · unexecuted

**FUTURE ACTIVATION BLOCKER.** The [runner index](https://github.com/actions/runner-images/blob/693a7c7b38612637b096bdd04dd4df230c3a8e7c/README.md)
links `windows-2025` to [inventory 20261213.340.1](https://github.com/actions/runner-images/blob/693a7c7b38612637b096bdd04dd4df230c3a8e7c/images/windows/Windows2025-VS2026-Readme.md).
It lists PowerShell 7.6.11, Git 2.56.1, rustup 1.29.3, Rust/Cargo 1.100.1,
Clippy 0.1.100, rustfmt 1.11.0 and SDK 10.0.26100.0. VS Enterprise
18.13.12503.80 is under Program Files. The [image transition notice](https://github.com/actions/runner-images/issues/15373)
also announces VS 2027. Neither proves that the selected image has exactly one
`Program Files (x86)/Microsoft Visual Studio/*/*/VC/Tools/MSVC/14.52.37025`
as required by [preflight](../../scripts/lib/toolchain.ps1), cl 19.52.37029.0,
link 14.52.37029.0, or consistent vcpkg selection. The label is mutable.
Confirm an eligible image and actual SDK, compiler, linker, shell, paths,
free space and Node 24 action support before a trial. Reassess any mismatch
explicitly. No installer or relaxation of preflight is part of this draft.

- Use the installed, verified x64 MSVC Rust profile. Respect [rustup precedence](https://rust-lang.github.io/rustup/overrides.html).
  The numeric pin or a preflight-approved, exactly matching stable alias must resolve
  to the expected host, releases and components. Disable auto-install. Create fresh
  Cargo and vcpkg roots under the job's temp directory. Pass only those paths via
  [GITHUB_ENV](https://docs.github.com/en/actions/reference/workflows-and-actions/workflow-commands#setting-an-environment-variable).
  Clear the image's `VCPKG_INSTALLATION_ROOT` in setup and Core. Reject incompatible
  overrides. Use the verified Cargo for [locked fetch](https://doc.rust-lang.org/cargo/commands/cargo-fetch.html)
  targeting `x86_64-pc-windows-msvc`. Core retains `--locked --offline`, the
  explicit target, `+crt-static`, native `-MT` and its own fresh target directory.
- Use only [Microsoft vcpkg 1a063e61fef35178469e1f944d9b9cf794e41205](https://github.com/microsoft/vcpkg/tree/1a063e61fef35178469e1f944d9b9cf794e41205)
  with its built-in ports, triplets, patches and source digests. No overlay,
  other registry, shared installation or prebuilt port cache. Fetch that object
  into an empty directory and verify detached HEAD. The [tool metadata](https://github.com/microsoft/vcpkg/blob/1a063e61fef35178469e1f944d9b9cf794e41205/scripts/vcpkg-tool-metadata.txt)
  selects [2026-11-30](https://github.com/microsoft/vcpkg-tool/releases/tag/2026-11-30).
  The draft checks the x64 release asset SHA-256
  `7C4019759E715731E068FE689B91E3C95C0DD2D3E64DA80300C0E90CC3CA565B`
  before invoking that executable by path. No global integration.
- [Classic install](https://learn.microsoft.com/en-us/vcpkg/commands/install) builds
  `freetype[brotli,bzip2,png,zlib]:x64-windows-static` with host
  `x64-windows`, [metrics disabled](https://learn.microsoft.com/en-us/vcpkg/about/privacy)
  and [--binarysource=clear last](https://learn.microsoft.com/en-us/vcpkg/reference/binarycaching).
  Check the resulting graph against the reviewed ports. Expect FreeType 2.15.0,
  brotli 1.2.1, bzip2 1.0.8#6 with tool, libpng 1.6.59#1, zlib 1.4,
  vcpkg-cmake 2026-11-09 and vcpkg-cmake-config 2026-07-21.
  Record fresh features, versions, ABIs, SPDX and installed-byte identities.
  The draft checks both configurations' C and resource compiler paths against
  preflight. Check the actual [toolset selection](https://learn.microsoft.com/en-us/vcpkg/users/triplets),
  SDK headers/libraries and build logs as part of qualification. A resource
  compiler path alone cannot establish every SDK input. Stop on any unexplained
  drift. A new build cannot prove the origin of Phase 2A's installed packages.

## Local validation and later decision

Use PowerShell 7.6.11 x64 and a fresh ignored `.local-artifacts/phase2b-<id>/tools`.
Obtain [actionlint 1.7.12](https://github.com/rhysd/actionlint/releases/tag/v1.7.12)
Windows amd64 and [YamlDotNet 18.1.1](https://www.nuget.org/packages/YamlDotNet/18.1.1).
Verify the release checksum and [NuGet catalog](https://api.nuget.org/v3/catalog0/data/2026.12.05.19.34.32/yamldotnet.18.1.1.json)
SHA-512 in the [report](../phase2b-local-ci-draft.md). Extract only
`actionlint.exe` and `lib/net10.0/YamlDotNet.dll` side by side. No installation.
From the repository root, substitute the evidence directory for the example ID.

```powershell
$root = '.local-artifacts/phase2b-d5c8d47cf6f5'
pwsh -NoProfile -File tools/ci/verify-draft.ps1 -ToolDirectory "$root/tools" -Draft docs/ci/drafts/windows-core.draft.yml.txt
pwsh -NoProfile -File tools/ci/test-draft.ps1 -EvidenceRoot $root
```

The validator pins the extracted bytes and supports only this one parsed shape.
Review any changed PowerShell block in full before updating its literal digest.
A static pass conveys no GitHub acceptance. After separate owner permission,
recheck source and workflow SHAs, action and tool versions, supply chain, runner
compatibility, network and private-log handling. Resolve every blocker, arrange
the approved default-branch and dispatch setup, then authorize at most one
controlled hosted trial. Record its URL, actual revisions, image, native inputs
and results. Stop on failure. Reruns, PR or automatic triggers, Desktop and
publication require new decisions. No date activates this plan.
