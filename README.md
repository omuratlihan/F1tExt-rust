# F1tExt-rust

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)

A Windows companion app for the League of Legends client, written in Rust. Manage your lobby, look up champion matchups during draft, and review match history from one window alongside the client.

**[Download for Windows (64-bit)](https://github.com/omuratlihan/F1tExt-rust/releases/latest/download/f1t-rust.exe)**

![Stats view showing match history and player statistics with sample data](docs/stats-765.png)

## Run on Windows

Double-click the downloaded `f1t-rust.exe` to start the app. The prebuilt app runs without a Rust or Cargo installation.

If you only see **Launch** and **Settings**, open the League client and sign in. The other tabs appear once F1tExt connects.

## Features

- **Lobby and champion select.** Choose a game mode and preferred roles, manage invites, and respond to swap requests. You can also enable automatic ready-check acceptance, picks, and bans.
- **Champion matchups.** Once an opponent locks in a champion, select your role and their champion to see up to three available picks based on Lolalytics matchup statistics.
- **Runes and item sets.** Search saved rune pages and item sets, identify imported entries, and delete ones you no longer use.
- **Match history.** Review individual scores and team totals, or find previous matches you shared with a particular player.
- **Client performance.** Enable low-spec mode and reduce client animations. The app backs up the settings it changes so you can return to your previous settings with **Restore**.

## Screenshots

The Stats preview above shows a sample match history. Expand a tab below to see its controls. All player and match data shown are examples.

<details>
<summary><strong>Game</strong> &mdash; Lobby and champion select</summary>

**Lobby**

![Lobby controls, role preferences, and invites](docs/game.png)

**Champion select**

![Champion select with a locked opponent and available counter picks](docs/draft.png)

</details>

<details>
<summary><strong>Profile</strong> &mdash; Status, presence, and profile settings</summary>

![Profile controls for status, presence, rank, and icons](docs/profile.png)

</details>

<details>
<summary><strong>Info</strong> &mdash; Player lookup</summary>

![Player lookup by Riot ID with a sample rank and client response](docs/info.png)

</details>

<details>
<summary><strong>Misc</strong> &mdash; Client and account tools</summary>

![Client controls, performance settings, and friend requests](docs/misc.png)

</details>

<details>
<summary><strong>Settings</strong> &mdash; Window and client preferences</summary>

![Window options, League install path, and settings backups](docs/settings.png)

</details>

<details>
<summary><strong>Launch</strong> &mdash; Before the client connects</summary>

![Client launcher with language and launch arguments](docs/launch.png)

</details>

## How it works

F1tExt connects to the running League client through its local HTTPS API (LCU API). The client tells the app whether you are in a lobby, in champion select, or on the post-game screen. F1tExt uses that state to send actions at the appropriate time. For example, if you enable auto-accept, the app waits for a ready check before sending the acceptance request.

Lobby details and match history come from the local client. F1tExt uses Riot Data Dragon to identify the patch version and Lolalytics for champion matchup statistics. It stores your preferences and settings backups on your PC under `%APPDATA%\F1tExt`.

## Build from source

You need 64-bit Windows, stable Rust with the MSVC toolchain, Visual Studio Build Tools with the **Desktop development with C++** workload and Windows SDK, and vcpkg.

1. In PowerShell, set `VCPKG_ROOT` to your vcpkg installation directory and install FreeType. This example assumes vcpkg is in `C:\vcpkg`.

   ```powershell
   $env:VCPKG_ROOT = 'C:\vcpkg'
   & "$env:VCPKG_ROOT\vcpkg.exe" install freetype:x64-windows-static
   ```

2. From the repository root, build the app.

   ```powershell
   cargo build --release --locked
   ```

3. Open the League client, sign in, and start F1tExt.

   ```powershell
   .\target\release\f1t-rust.exe
   ```

If League is installed in a custom directory, set the installation path in the app or point the `F1T_LEAGUE_LOCKFILE` environment variable to the client's `lockfile`. To run the unit tests, use `cargo test --release --locked` from the repository root.

## Credits and AI assistance

The interface uses Dear ImGui. [Dear ImGui license](native/imgui/LICENSE.txt)

AI tools assisted with the development of F1tExt and the preparation of this documentation.

## License

Copyright (c) 2026 F1tExt-rust contributors.

This project is licensed under the GNU General Public License v3.0. Read the full terms in [LICENSE](LICENSE).