# Phase 0 Windows baseline

**17 December 2026 · Windows 11 Pro x64 · build 10.0.26300.10251 · x64 PowerShell**

**Historical Phase 0 results at the reference commit.** Formatting passed, all 79 release
tests passed, the x64 Windows application built and its synthetic Stats frame
was visually verified. Strict Clippy exited 101 on 10 existing diagnostics.
No application code was changed. Performance remains unmeasured.

The [Phase 0.1 verification](phase0.1-clippy-cleanup.md) covers later uncommitted
edits. It records the clean Clippy run, both test profiles and a new capture.
The original commands, artifact hash and findings below describe Phase 0.

## Snapshot

| Evidence | Observed locally |
| --- | --- |
| Git root and only worktree | `%USERPROFILE%\source\repos\F1tExt-rust`, with the profile name omitted |
| Original state | `main` tracking `origin/main`. `git status --short --branch --untracked-files=all` printed only `## main...origin/main`. No changes to isolate or preserve. |
| Evaluated HEAD | `199da0e311e98fe193295783f24b15e0193e6207`, identical to the review reference and local `origin/main` |
| Identity | `origin` fetch and push both resolve to `github.com/omuratlihan/F1tExt-rust.git` (sanitized). The latest commits cover README download links and the screenshot gallery. The manifest and lock agree on `f1t-rust` 0.1.0. |
| Local preparation | No matching local branch existed. `git switch -c chore/f1text-phase0-baseline` exited 0 at the same SHA. The follow-up reused this worktree and both untracked documents. No reset, stash, commit or change to the application remote. |

`git rev-parse --show-toplevel`, `git branch --show-current`, `git rev-parse --verify HEAD`,
`git worktree list --porcelain` and the status check exited 0. No applicable `AGENTS.md`
was found. The existing `docs/` files were image assets. The only new files outside
ignored `target/` are the two Phase 0 documents.

`git diff --exit-code HEAD` and `git diff --cached --exit-code HEAD` returned 0
for the tracked checkout and index. The SHA-256 values of both Cargo files,
`build.rs` and `.cargo/config.toml` matched the initial readings. A separate
blob check found that `src/palette.rs` already has CRLF in HEAD. Its unfiltered
bytes match that blob exactly.

For the two untracked documents, a temporary index under `target/` used
`git read-tree HEAD` and `git add --intent-to-add`.
`git diff --check -- docs/phase0-baseline.md docs/rust-migration-roadmap.md`
returned 0 with both additions included. The worktree's real index stayed clean.

## Build inputs and host tools

The [README](../README.md) matches the Windows build path. [Cargo.toml](../Cargo.toml)
defines one Rust 2024 application with thin release LTO. [Cargo.lock](../Cargo.lock)
is format 4 with 296 package entries including the application. Its Git blob is
`0f3e17effa2fca4c25c8f4c129a51d3def3221bc`. These entries cover multiple targets.
For the native checks Cargo fetched the locked dependencies for the x64 MSVC target.

* `imgui` 0.12.0 enables FreeType and `imgui-sys` 0.12.0 enables vcpkg. The lock
  includes `vcpkg` 0.2.15, a Rust helper. The build also needs an external vcpkg
  installation with `freetype:x64-windows-static`.
* [The target configuration](../.cargo/config.toml) passes `-C target-feature=+crt-static`
  for `x86_64-pc-windows-msvc`. No project toolchain pin or vcpkg manifest was found.
* [build.rs](../build.rs) uses `DEP_IMGUI_THIRD_PARTY` and `cc` 1.11.0 to compile
  `native/dx11.cpp` and `native/imgui/imgui_impl_dx11.cpp` as C++17 with
  `IMGUI_USE_WCHAR32`, then links D3D11 and DXGI. The OpenGL runtime fallback
  still requires this build step.

### Initial inventory before installation

| Probe | Original result |
| --- | --- |
| `Get-CimInstance -ClassName Win32_OperatingSystem`, `RuntimeInformation` and registry build/UBR | Windows 11 Pro, 26H2, x64 OS and process. The initial restricted profile listing was denied. A scoped read-only host check confirmed the OS and checked the tool paths. |
| `git --version` | Exit 0, `2.56.1.windows.1` |
| `rustup show`, `rustc -Vv`, `cargo -V`, `rustfmt --version`, `cargo clippy --version` | Each produced PowerShell `CommandNotFoundException` before process creation. No native exit codes. Active toolchain, installed targets, stable x64 MSVC Rust, rustfmt and Clippy could not be verified. |
| `vswhere.exe -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath` | Exit 0 with no path. `cl.exe` was absent from ordinary PATH. |
| `vswhere.exe -all -prerelease -products * -format json -utf8` | Exit 0. Build Tools 2026 `18.12.12412.261` at `%ProgramFiles(x86)%\Microsoft Visual Studio\18\BuildTools`. Both `isComplete` and `isLaunchable` were false. |
| MSVC and Windows SDK file checks | Toolset `14.52.37025`. Direct `Hostx64\x64\cl.exe` invocation exited 0 and reported `19.52.37029` for x64. Found `link.exe`, static CRT libraries and Windows Kits `10.0.26100.0` headers, x64 D3D11/DXGI libraries and `rc.exe`. |
| `vcpkg version` | PowerShell `CommandNotFoundException`, no native exit code. No `VCPKG_ROOT`, VS vcpkg component, executable or installed static FreeType package located. Package version unknown. |

`vswhere.exe` was found in `%ProgramFiles(x86)%\Microsoft Visual Studio\Installer`.
Checks covered process, user and machine environment variables, command resolution,
`%USERPROFILE%\.cargo\bin`, `%USERPROFILE%\.rustup\toolchains`, vcpkg integration markers,
Visual Studio, common program, package manager and source directories. A broader
Program Files search reported access denied in a protected system directory.
An installation in an unsearched custom location remains possible.

To check the incomplete VS registration, a fresh ignored `target/phase0-msvc-<GUID>/`
held a standalone `sdk.cpp` including Windows, D3D11, DXGI and `vector` headers,
a 64-bit pointer assertion and an empty successful `main`. With `PHASE0_VARS` set
to the discovered `VC\Auxiliary\Build\vcvars64.bat`, the following exited 0.

```bat
call "%PHASE0_VARS%" && cl.exe /nologo /std:c++17 /EHsc /MT sdk.cpp d3d11.lib dxgi.lib /Fe:sdk.exe
```

The probe produced only local `sdk.obj` and `sdk.exe` beside its source. It was
never launched and exercised neither the application nor FreeType.

### User installation on the same Windows host

The follow-up rechecked the branch, SHA, untracked documents, PATH, user and
machine settings and likely installation locations. No existing Rust or vcpkg
installation, custom homes or triplet overrides were found. Installation logs
and the downloaded installer are local to
`target/phase0-native-bf4b93d826d04698903aabbc5384f9e9/`.

The [official Windows x64 Rust installer](https://rust-lang.org/tools/install/)
matched the published SHA-256
`38027d51d69a5d05493627a0634dbea52d6cd793c8f072d2373d3f4163eec7db`.
`rustup-init.exe -y --default-host x86_64-pc-windows-msvc --default-toolchain stable --profile default`
exited 0. The [default profile](https://rust-lang.github.io/rustup/concepts/profiles.html)
installed all six components under `%USERPROFILE%\.rustup` with command proxies in
`%USERPROFILE%\.cargo\bin`. The installer added that bin directory to user PATH.

| Command | Exit | Observed |
| --- | --- | --- |
| `rustup -V` | 0 | 1.29.3 (`edbc831ce`) |
| `rustup show`, `rustup target list --installed` | 0 each | `stable-x86_64-pc-windows-msvc` active and default. Host and sole installed target `x86_64-pc-windows-msvc`. |
| `rustup component list --installed` | 0 | cargo, clippy, rust-docs, rust-std, rustc, rustfmt |
| `rustc -Vv` | 0 | 1.100.1 (`20ddd0171`, 2026-11-25), LLVM 23.1.5 |
| `cargo -V` | 0 | 1.100.1 (`3acc79c0c`, 2026-11-05) |
| `rustfmt --version`, `cargo clippy --version` | 0 each | rustfmt 1.11.0-stable, Clippy 0.1.100 (`20ddd01716`) |

The [official vcpkg checkout and bootstrap](https://learn.microsoft.com/en-us/vcpkg/get_started/get-started)
used `%LOCALAPPDATA%\Tools\vcpkg` outside the application tree. The previously
unset user `VCPKG_ROOT` was set to this path and verified in a new host process.
No global MSBuild integration or machine-wide Visual Studio change was made.

| Command | Exit | Observed |
| --- | --- | --- |
| `git clone --depth 1 https://github.com/microsoft/vcpkg.git "$env:VCPKG_ROOT"` | 0 | Source SHA `1a063e61fef35178469e1f944d9b9cf794e41205` |
| `& "$env:VCPKG_ROOT\bootstrap-vcpkg.bat" -disableMetrics`, `& "$env:VCPKG_ROOT\vcpkg.exe" version` | 0 each | Bootstrap verified the signature. Tool version `2026-11-30-43a535d19973ad34883828ded8ccac274e6905ed`. |
| `& "$env:VCPKG_ROOT\vcpkg.exe" install freetype:x64-windows-static` | 1 | CMake failed to start the child command for Ninja acquisition during compiler detection. `vcpkg_find_acquire_program.cmake:110` reported `no such file or directory`. |
| `& "$env:VCPKG_ROOT\vcpkg.exe" fetch ninja` | 0 | Acquired Ninja 1.13.2 directly. |
| `& "$env:VCPKG_ROOT\vcpkg.exe" install freetype:x64-windows-static --debug` | 0 | FreeType 2.15.0 with Brotli, bzip2, PNG and zlib. Both debug and release libraries built. |
| `& "$env:VCPKG_ROOT\vcpkg.exe" list freetype` | 1, then 0 | Sandbox denied opening `vcpkg-running.lock` (Windows error 5). The authorized host process confirmed the installed package and features. |

The first failure occurred before the compiler check could finish. A separate
CMake 4.4.5 probe could launch `vcpkg.exe version` by its full path. The retry
paired an explicit Ninja fetch with these process-local Windows short paths.
Their individual effects were not isolated.

```powershell
$fs = New-Object -ComObject Scripting.FileSystemObject
$env:VCPKG_ROOT = $fs.GetFolder($env:VCPKG_ROOT).ShortPath
$env:TEMP = $fs.GetFolder($env:TEMP).ShortPath
$env:TMP = $fs.GetFolder($env:TMP).ShortPath
```

vcpkg found `Hostx64\x64\cl.exe` for both the host tools and static target.
There was no need to set `VCPKG_VISUAL_STUDIO_PATH`, run a developer shell
manually or repair VS registration. The incomplete `vswhere` flags remained.

The package status was `install ok installed` for `x64-windows-static`.
`BUILD_INFO` reported both CRT and library linkage as static. Under
`%VCPKG_ROOT%\installed\x64-windows-static` the checks found `include\ft2build.h`,
`include\freetype\freetype.h` and valid archive headers for `lib\freetype.lib`
(7,363,800 bytes) and `debug\lib\freetyped.lib` (5,703,050 bytes).
Both debug and release `imgui-sys` build scripts reported link search in
`x64-windows-static\lib` and `rustc-link-lib=freetype`.

Each Cargo shell prepended the confirmed Rust bin directory to its existing
process PATH and set the full vcpkg path, as shown below. The user PATH was
otherwise preserved. No [triplet override](https://docs.rs/vcpkg/latest/vcpkg/)
or compiler override was needed. The repository's static CRT flag stayed in effect.

```powershell
$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"
$env:VCPKG_ROOT = Join-Path $env:LOCALAPPDATA 'Tools\vcpkg'
```

## Application checks

The initial inventory could not run Cargo. After installation the commands
ran sequentially from the Git root. The release build reused the test build's
compiled dependencies. No lockfile rewrite, formatting change, diagnostic
suppression or test filter was applied.

| Command from the Git root | Outcome | Exit code |
| --- | --- | --- |
| `cargo fmt --all --check` | PASS, no formatting differences | 0 |
| `cargo fetch --locked --target x86_64-pc-windows-msvc` | PASS, registry and package downloads succeeded | 0 |
| `cargo clippy --all-targets --locked -- -D warnings` | FAIL, 10 source diagnostics under Clippy 0.1.100 | 101 |
| `cargo test --release --locked` | PASS, 79 passed in 0.32 s of harness time | 0 |
| `cargo build --release --locked` | PASS, optimized Windows executable produced | 0 |
| `.\target\release\f1t-rust.exe --capture-layout target\phase0-gui-5613fb9b9eb9429c8db3f2abff5787fd\layout.ppm --no-font-cache` | PASS, Direct3D 11 capture and visual check | 0 |

`git grep -n -E '^[[:space:]]*#\[test\]' HEAD -- 'src/*.rs'` exited 0 and returned
**79 declarations** across 16 files. Independently, the release harness reported
**79 discovered, 79 executed, 79 passed, 0 failed, 0 ignored, 0 measured and
0 filtered out**. The suite uses fixtures, queued `Lcu::mocked` requests, a
prefilled Counter cache and temporary files.

`target\release\f1t-rust.exe` was 6,189,056 bytes. SHA-256 was
`9bb346d7b24f5ea072e1a0105532bbaefbe15d4d307683ea8c3449c72366f2dd`.
`dumpbin /headers` confirmed an x64 Windows GUI image. `dumpbin /dependents`
listed D3D11 and OpenGL system libraries and no direct FreeType DLL import.
Both inspections exited 0. The binary is local and unpublished.

### Strict Clippy findings

Clippy reported 10 errors for the binary and 10 for its test target. The log
contains 10 distinct locations, counted once below. These are source lints
promoted to errors by `-D warnings`.
Package acquisition, compilation and linking succeeded for the release checks.

| Lint | Locations under `src/` | Count |
| --- | --- | --- |
| `chunks_exact_to_as_chunks` | `font_cache.rs:76`, `font_cache.rs:210`, `font_cache.rs:232` | 3 |
| `collapsible_if` | `postgame.rs:157`, `main.rs:1081` | 2 |
| `type_complexity` | `stats.rs:128` | 1 |
| `manual_checked_ops` | `stats.rs:244` | 1 |
| `needless_range_loop` | `ui.rs:1303` | 1 |
| `manual_is_multiple_of` | `windows_ops.rs:282`, `windows_ops.rs:283` | 2 |

### Selected synthetic check

`src/main.rs:366–455,607–709,962–975,1159–1182,1334–1382` recognizes
`--capture-layout`, `--capture-game`, `--capture-draft` and `--capture-report`
**with a following output path**. Layout selects the Stats fixture and defaults,
skips preference loading, automation, LCU and Counter workers, and avoids the
Data Dragon lookup. `--no-font-cache` disables the persistent atlas cache.
`src/graphics.rs:271–303` writes binary P6 PPM data.

One release process ran on the Windows desktop. The launcher waited on that
process with a 45-second limit. It exited normally with code 0 and empty stderr.
It reported a built font atlas, Direct3D 11 and a saved **765 × 560** layout.
The P6 file had a 15-byte header, maximum channel value 255, exactly 1,285,200
RGB bytes and 29 distinct colors. The viewer could not read PPM directly.
A lossless PNG conversion of the same pixels showed the selected Stats tab,
legible match history, champion totals, a player list and shared matches.
Both files and the process logs remain in the fresh ignored capture directory.
This single check covers fixture rendering only. OpenGL, live behavior and
interaction performance were outside the run.

No normal launch or live probe was used. Normal startup may load saved automation.
`--smoke` can start the client worker. `--private-room-smoke` creates a real room,
attempts to add a bot and closes the room (`src/private_room.rs:184–213`).

## Findings at the evaluated commit

These are control-flow observations. No Windows reproduction or frequency estimate
is implied. Line numbers refer to files under `src/` at the SHA above.

| Confirmed in source | Evidence and consequence |
| --- | --- |
| A. A persistent preferences error blocks normal close | `main.rs:1003–1016` returns before setting the close flag or calling `target.exit()`. `preferences.rs:152–160,375–383` rejects invalid JSON or an unreadable file before writing. A repeated close can hit the same error indefinitely. Keep that file protection. |
| B. Patch loading can stall within a session | `stats.rs:614–620` sets the player, then ignores a failed LCU game-version request. `main.rs:481–492` retries only with an empty player name. Data Dragon requires an existing prefix and updates only the display (`main.rs:919–925,962–975`). `counter.rs:83–91` rejects a missing patch. Retry resets request and pickability state (`ui.rs:659–693`) without fetching a patch. Returning an error alone leaves the name guard in place. |
| C. Automation can fail silently | `ready.rs:190–197,228–241` drops the accept and draft results. `champ_select.rs:746–809` propagates immediate pick/ban, swap and chat errors to that caller. Late actions and bench choices already have feedback paths. |
| D. Bot capability validation accepts every UI level | `ui.rs:255–266` uses the global list. `stats.rs:858–867` relies on `Bot::supports`, which accepts the global list **or** advertised levels. `private_room.rs:33–37,61–67` also maps absent and explicitly empty metadata to the same vector. |
| E. Saved capture exclusion may appear active after rejection | `main.rs:706–708` discards the startup result from `windows_ops.rs:48–65`. `ui.rs:2149–2152` reads the saved preference. The interactive toggle already handles rejection (`main.rs:1129–1138`). |

### Conditional risks and evidence still needed

* **F. Auto lobby can wait for Honor.** With a valid game, zero votes and an empty eligible
  list, `honor.rs:83–101` returns before marking completion. An active matching
  ballot can then hold Auto lobby when auto-honor is enabled
  (`postgame.rs:243–255,305–338`). The existing zero-vote test has an ally
  (`honor.rs:315–330`). A second test explicitly expects an empty zero-vote
  snapshot to populate later (`honor.rs:517–553`). Simply reordering the checks
  would break this case. Both mock tests passed. [Riot's LCU overview](https://developer.riotgames.com/docs/lol#league-client-api)
  gives no terminal-state rule here. Confirm the protocol signal for a finished
  ballot before changing behavior. Real payload frequency is unknown.
* **Minimize and resume need a Windows check.** Zero size returns before `frame_time` advances, while
  continuous redraw, an active control or a draft deadline can schedule an old
  `WaitUntil` (`main.rs:1048–1055,1254–1265`). Measure wakeups and CPU on Windows.
* **Chat delivery can be ambiguous.** `champ_select.rs:678–690` increments `sent` after a successful
  response. A lost acknowledgement could lead to a duplicate POST. Test this
  outcome as part of C. No chat message was sent.
* **Counter URLs depend on display names.** The client supplies champion names (`stats.rs:664–695`,
  `champ_select.rs:199–207`). Outside three ID exceptions, `counter.rs:92–103`
  strips non-ASCII characters. Check localized names against canonical provider
  slugs by champion ID. Actual locale failures remain unverified.
* **DPI scaling is fixed at 1.0** in `main.rs:403`. Check font sizing, atlas cache
  invalidation, input coordinates and renderer scaling together across monitors.

Preserve loopback-only LCU destinations, route and generation checks, disabled
proxies and redirects, and bounded timeouts (`lcu.rs:233–237,266–296`). Retain
account/schema checks and read-back verification for performance backups
(`client_performance.rs:58–83,125–188`), unknown preference fields, atlas
signature, size, checksum and glyph checks (`font_cache.rs:68–147`), and the
DX11 initialization fallback to OpenGL (`graphics.rs:156–182`).

## Handoff from Phase 0

The outstanding check at the reference commit was strict Clippy.
[Phase 0.1](phase0.1-clippy-cleanup.md#diagnostics-and-review) addressed the
10 sites in the working tree. The first reliability change in the
[roadmap](rust-migration-roadmap.md) remains close recovery after a failed
save, with the original invalid settings file preserved.
