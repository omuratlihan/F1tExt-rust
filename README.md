# F1tExt-rust

A Windows companion app for the League of Legends client, written in Rust. Manage your lobby, look up champion matchups during draft, and review match history from one window alongside the client.

![Stats view showing match history and player statistics with sample data](docs/stats-765.png)

[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)

## Run on Windows

On 64-bit Windows, open the repository's **Releases** page and download `f1t-rust.exe` from the release's **Assets** section. Open the League client, sign in, and double-click the executable. The prebuilt app runs without a Rust or Cargo installation.

## Features

- **Lobby and champion select.** Choose a game mode and preferred roles, manage invites, and respond to swap requests. You can also enable automatic ready-check acceptance, picks, and bans.
- **Champion matchups.** Once an opponent locks in a champion, select your role and their champion to see up to three available picks based on Lolalytics matchup statistics.
- **Runes and item sets.** Search saved rune pages and item sets, identify imported entries, and delete ones you no longer use.
- **Match history.** Review individual scores and team totals, or find previous matches you shared with a particular player.
- **Client performance.** Enable low-spec mode and reduce client animations. The app backs up the settings it changes so you can return to your previous settings with **Restore**.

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

This project is licensed under the GNU General
Public License v3.0. See LICENSE for details.