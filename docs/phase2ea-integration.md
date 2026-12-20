# Phase 2E.A · Windows Core and main integration

## Hosted qualification

[Run 50584899425, attempt 1](https://github.com/omuratlihan/F1tExt-rust/actions/runs/50584899425/job/156085920331)
qualified only [`d4fd9133d0d3c68f72acb568a78b0e2ec1d37c5a`](https://github.com/omuratlihan/F1tExt-rust/commit/d4fd9133d0d3c68f72acb568a78b0e2ec1d37c5a)
on `ci/f1text-hosted-core`. Approval input, event, workflow and checkout
all matched. On standard GitHub-hosted `windows-2025` x64, bootstrap,
36 tooling controls, formatting, strict Clippy, all 165 tests in each of
debug and release, and the locked release build passed. Hosted Desktop
did not run. The [two earlier failures](phase2d.3-hosted-msvc-compatibility.md)
remain part of the record.

## Integration provenance

On `integrate/f1text-verified-core`, merge `3bf038261940c9395a7ed849e2cc8eaa34b6ae3b` joins
`dc7ec5376f88700c833181c43313fe590f360c64` (first parent) and the
qualified source (second parent). It preserves all 17 development commits
and [PR #1](https://github.com/omuratlihan/F1tExt-rust/pull/1). Its tree
`5e27333766bfccd6d082cd9110944c9873e3fd1e` matches the source exactly.
**The integration merge and this documentation follow-up have no hosted
qualification.**

The sole add/add conflict was `.github/workflows/windows-core.yml`.
Registration matched the original development workflow. The resolution
keeps the qualified diagnostics, fixed hosted profile and `-HostedCore`
checks. The [manual workflow](ci/local-draft-contract.md) still requires
the exact SHA and matching operator and Git headers. It has read-only
permissions and no automatic triggers, cache, artifact uploads or releases.

## Local merge checks

The [verifier](local-verification.md) tested the resolved merge before commit
with an empty index. The receipt records the first parent as HEAD and a dirty
checkout. All 69 execution inputs matched the hosted manifest
`9E163E4EAB5D792A0A7346AC844FBE46EF5DF1DA17C92E1B870F9DA30826F04B`.
The local executable SHA-256 was
`F7D0DDBA929EBBC3ED513633B4FB44B829312BEAA43BBF821FD9C5FB3E588655`.
The hosted binary differed.

- Formatting, strict Clippy, 165/165 debug and release tests, the release
  build, whitespace, index and all 36 tooling controls passed.
- Pinned actionlint, 40 policy cases and 24 diagnostic probes passed. The
  dispatch simulation rejected the first parent's GitHub web committer.
  All 95 controls then passed unchanged on a detached checkout of the
  source and again on the clean integration merge. Both carry matching
  author and committer identities.
- All 16 reserved Desktop groups passed on the sealed local build. Separate
  offline Stats checks covered reconnects, timeout, retry and two stale
  replies per renderer on DX11 and OpenGL. See the PR for final tip checks.

## Decision and limits

Owner review and separate merge authorization are pending. A new hosted
run needs explicit owner approval for its exact commit. The current guard
accepts only `ci/f1text-hosted-core` and rejects main and the integration branch.

Public release remains unqualified. See the [matrix](phase1-verification-matrix.md)
for live League and provider compatibility, capture effectiveness, terminal-empty
Honor ballots, mixed DPI, offscreen OpenGL readback, older Windows, handle
reuse, automatic fallback and other open limits.
