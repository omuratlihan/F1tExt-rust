# F1tExt 1.0.0 for Windows

Review recent matches, find shared games and manage the League of Legends
client from one window. F1tExt runs on 64-bit Windows and uses Rust, Dear
ImGui and FreeType. It supports Direct3D 11 and OpenGL.

**Version 1.0.0 identifies this source tree.** [PR #3](https://github.com/omuratlihan/F1tExt-rust/pull/3)
records the tested revision, Windows results and remaining limitations.
There is no 1.0.0 installer or public binary here. The [earlier release](https://github.com/omuratlihan/F1tExt-rust/releases)
predates this interface. See [what changed](CHANGELOG.md) and
[the engineering checks](docs/autonomous-program.md). Native interaction,
live compatibility and distribution require separate evidence.
Use the [offline verification guide](docs/local-verification.md) to try
synthetic views without connecting to League.

![Stats showing recent games, champion totals and previously encountered players](docs/stats-765.png)

All screenshots here are **OFFSCREEN/SYNTHETIC**. They use invented players
and matches at 765 × 560 and simulated 100% scale.
[Compare the earlier interface and see recovery examples](docs/ux/README.md).

## Find your way around

**Waiting for League** means the app is waiting for the local client.
**Launch** and **Settings** are available while disconnected. If your install
is in a custom location, choose the folder containing `LeagueClient.exe` in
Settings. **Waiting for player** means the client has connected and identity
is still loading. Check the name at the top before taking any action.

| Tab | What to look for |
| --- | --- |
| Game | Lobby modes, preferred roles, invitations and private bots. Switch to Draft & Counter for champion choices, matchups, swaps and chat. Postgame & reports contains honor and manual report review. Expand Manage builds & runes from any panel. |
| Profile | Presence, status, displayed rank, badges, icons and background. |
| Player search | Look up an ID, use **Me** for your own profile, then check the displayed identity before any social request. |
| Stats | Load ranked data, restrictions, mastery and up to 20 recent matches. Select a game for team totals and individual scores. Load recent players and filter by name for shared games. |
| Tools | Client selection, performance options, restore, minimap scale, champion IDs, social and account tools. |
| Settings | Window size, capture preference, League folder, game settings backups and client maintenance. |

Use **Ctrl+1** through **Ctrl+6** to select a visible tab by position when
the window has focus and you are outside an editor or dialog. Hover over a
tab or a **(?)** for help. In champion search, use the arrow keys and Enter
to select a result or Escape to back out. Use Tab to focus controls and
Space to activate a focused button.

## Read the result before retrying

- A checked preference enables a feature. **Acknowledged** means the client
  accepted a request. **Confirmed** means a later observation showed its effect.
  If the outcome is **unknown**, inspect the client before deciding what to do.
  A timeout can happen after the action took effect.
- If history fails to load, use **Retry history** when the client is ready.
  **Retry match details** reloads only the selected game. Refreshing history
  clears the selection. The app labels previous results if a refresh fails.
- In **Manage builds & runes**, searching only filters the list. Review every
  entry in the [deletion dialog](docs/ux/README.md#review-before-deleting),
  including hidden matches. **Delete imported** uses name and ID prefixes.
  A page you named yourself may match. Use Escape or **Cancel** to go back.
- If saving fails on exit, **Cancel** or Escape keeps the app open. Correct
  the problem and choose **Retry save**. **Exit without saving** discards
  unsaved changes. Keep the original file when recovering malformed settings.
- **Import backup** sends game settings first and input settings second.
  One can change without the other. Check both in League before retrying.
  After a scale change, use **Tools** → **Read minimap scale** to see
  the value reported by the client.
- The capture preference shows the request and what Windows could verify.
  Recording may still be possible. Client maintenance can close League and
  Riot processes. Finish your session before using it.
- Draft lookups require a current game and explicit visibility. A missing
  name can mean the client withheld that information. External team search
  sends visible Riot IDs and the region to the chosen site. They can remain
  in browser history.
- Dodge may close a private lobby. The refund action targets the first
  purchase returned by the store, which may be different from the latest
  one. Keep account actions offline during this review.

<details>
<summary>Lobby, Draft and postgame</summary>

![Lobby modes, bot choices and invitations](docs/game.png)
![Draft with champion selectors, matchups and chat](docs/draft.png)
![Postgame with honor status and report review](docs/ux/postgame.png)

</details>

<details>
<summary>Profile, player lookup and tools</summary>

![Status, presence, rank and appearance](docs/profile.png)
![Synthetic player result with identity and rank](docs/info.png)
![Client, social and account tools](docs/misc.png)

</details>

<details>
<summary>Launch and preferences</summary>

![Disconnected view and launch options](docs/launch.png)
![Capture status, installation folder, backups and maintenance](docs/settings.png)

</details>

## Data and account safety

F1tExt uses the local League Client HTTPS API. Ordinary startup can connect to
a running client and act on saved preferences, including ready checks, champion
selection, bans, messages and postgame actions. The app also uses Riot Data
Dragon for patch information and Lolalytics for matchup data. External lookup
links can open a browser. Settings and game settings backups live under
`%APPDATA%\F1tExt`. The optional `F1T_LEAGUE_LOCKFILE` override points to a
local lockfile. Keep its contents, logs and personal configuration private.

Keep this version offline pending review of the existing automation, player
data and account actions against [Riot's third-party application rules](https://support.riotgames.com/en-us/riot/events/third-party-applications),
[general policies](https://developer.riotgames.com/policies/general) and
[League Client guidance](https://developer.riotgames.com/docs/lol).
Registration, approval and live compatibility have not been verified.
The [feature and data inventory](docs/release-review.md) records the
operations to withhold, including automated choices and account changes.

## Build and check 1.0.0 on Windows

Use Rust 1.100.1 for `x86_64-pc-windows-msvc`, Visual Studio's **Desktop
development with C++** workload, a Windows SDK and static x64 FreeType with
brotli, bzip2, PNG and zlib. Set `VCPKG_ROOT` in PowerShell to the existing
vcpkg installation. Use an x64 Developer PowerShell where `rc.exe` is on
the search path, or set `F1TEXT_RC` to the full path of the Windows SDK
resource compiler in that shell. The verification scripts select and hash
their own SDK tools. See [the verified Windows profile](docs/local-verification.md#local-profile-and-missing-prerequisites)
for exact versions, dependencies and cache setup.

From the source root, after preparing the pinned dependencies, run

```powershell
cargo test --locked --offline
cargo build --release --locked --offline
& .\target\release\f1t-rust.exe --version
```

With the default Cargo output directory the last command prints
`F1tExt 1.0.0` and exits before client discovery. Windows file properties
and **Settings → About F1tExt** show the same version. To inspect the UI
offline, run the following command when your desktop is free. Opening the
EXE without arguments can apply saved actions to a running client.

```powershell
& .\target\release\f1t-rust.exe --stats-test-history
```

Choose **Load last 20 matches**, then press **Enter** to deliver the simulated
response. Repeat for a selected match. The scenario deliberately includes
delayed replies, account changes and failures. Use `--stats-test-history-opengl`
in place of `--stats-test-history` to check the OpenGL renderer.

For an approved private installation, keep the supplied executable,
licenses and notices together in a new user-writable folder. No service
or driver installation is required. Keep previous builds separate and
back up `%APPDATA%\F1tExt` with the app closed before switching versions.
Remove the application folder to uninstall. Retain personal preferences
and backups separately. See [recovery](docs/unreleased.md#recovery).

For a private build with compiler path remapping, full lint, both test
profiles and a sealed executable, use `scripts/verify-local.ps1 -Suite Core`.
Keep ordinary developer builds private. For a noninteractive visual check,
pass that Core ID to `scripts/verify-offscreen.ps1`. Never use a bare
executable as an offline smoke test.

[Program status and release gates](docs/autonomous-program.md) ·
[Local verification](docs/local-verification.md) ·
[Dear ImGui license](native/imgui/LICENSE.txt) ·
[GPL-3.0-only](LICENSE)

Copyright © 2026 F1tExt-rust contributors. AI tools assisted with development
and documentation.

F1tExt is based in part on the work of the [FreeType Team](https://freetype.org/).
Portions are copyright © 1996–2026 The FreeType Project.

F1tExt is independent of Riot Games. Riot Games does not endorse F1tExt, and
the views expressed here belong to the contributors. They do not represent
Riot Games or anyone involved in producing or managing its properties.
Riot Games and all associated properties are trademarks or registered
trademarks of Riot Games, Inc.
