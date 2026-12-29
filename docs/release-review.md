# Release review for the Windows branch

**Hold the public build, including a prerelease.** This is an engineering
assessment of the source on 2026-12-25. It records no Riot approval, live
test, legal clearance or anti-cheat assurance. Normal startup can connect
to a running client and use saved automation. Use only the
[offline verification paths](local-verification.md) for this review.

## What the owner needs from Riot

1. Register or update the product in the [Developer Portal](https://developer.riotgames.com/).
   Record the current features, user flow, endpoint methods and purposes,
   data recipients and retention. Request an audit of the changes. Riot's
   [general policy](https://developer.riotgames.com/policies/general) and
   [League policy](https://developer.riotgames.com/docs/lol)
   cover player-facing products even without a conventional developer API key.
   Review the [game-specific rules](https://developer.riotgames.com/policies/game-specific)
   and check the required visible legal text against the exact shipping UI and
   documentation. Settings and the README carry an independent notice.
2. Disclose **all** local client use. The
   [League Client API guidance](https://developer.riotgames.com/docs/lol#league-client-api)
   describes an unsupported interface and asks developers to identify endpoints
   and uses, including client-only integrations. Include Riot Client, store,
   provider and browser flows separately. Use templates for identifiers.
   Never submit credentials, private paths, session dumps or user histories.
3. Obtain a recorded decision on the proposed scope, especially actions made
   for a player, access to nonpublic information and effects on others.
   [Third-party application guidance](https://support.riotgames.com/en-us/riot/events/third-party-applications)
   flags scripting and information advantages. [Terms of Service section 7](https://www.riotgames.com/en/terms-of-service)
   restrict unauthorized automation, abuse and interference. Review applicable
   [API terms](https://developer.riotgames.com/terms), player privacy, attribution
   and separate data-provider permissions. Portal registration alone cannot
   establish permission for any particular operation.
4. Withhold each unapproved operation. Exclude or disable it in the proposed
   public product if clearance is unavailable. A release with narrower scope
   needs explicit product review and a fresh test record, including startup
   with old settings. Do not conceal the behavior or experiment on live accounts.

## Feature and data inventory

**Read** means an intended lookup. **Write** includes a request whose final
effect can remain unknown. **External** includes browser handoffs. **Local**
covers files, processes and Windows APIs. All rows require scope review.
The last column identifies additional concerns before any public use.

| Workflow and source | Access and effect | Decision or question |
| --- | --- | --- |
| [Connect](../src/lcu.rs), [launch](../src/preferences.rs), [Windows operations](../src/windows_ops.rs) | Local and read. Select an installation or process, read local connection metadata and identify the player. Launch, additional client and legacy options affect processes. | Verify allowed discovery, launch and multi-client behavior. Keep connection secrets on the machine. Withhold multi-client and legacy controls pending review. |
| [Stats and Player search](../src/stats.rs) | Read. Current or searched identity, matches, shared players, rank, mastery, behavior warnings and restrictions. Local copying of names, IDs and profile JSON. | Minimize personal data, confirm visibility and handling of restricted profiles. Clipboard and clipboard history are disclosure surfaces. |
| [Lobby and queue](../src/game.rs), [private rooms](../src/private_room.rs) | Read queues, roles, players, invitations and bot metadata. Write lobby creation or closure, role preferences, invitations and responses, queue start or stop, ready response and custom bots. | Confirm permission for each operation, including effects on other members. A verified lobby ID and allowed bot difficulty only address correctness. |
| [Auto-accept](../src/ready.rs) | Read game phase and ready check. Write an automatic acceptance. | Withhold. The request commits a player to a match without a fresh choice. |
| [Champion select](../src/champ_select.rs) | Read availability and session. Write hover, pick or ban, alternative or random choice, bench swap, champion, position and order responses. Some operations run on timers. | Withhold automated choices and responses. Review manual controls separately. Preserve player decision-making. |
| [Draft chat](../src/automation.rs) | Read Riot Client chat participants for a conversation ID. Write configured messages or side announcements to League chat. Repetition is configurable. | Withhold automatic and repeated posts. Review user control, recipient scope and spam risk. |
| [Scout and team search](../src/champ_select.rs) | Read draft teammates, profile and region. Mastery lookup uses POST. External browser links can send visible Riot IDs and region to OP.GG, U.GG, PORO.GG or Porofessor. | Withhold pending anonymity, competitive-use and data-sharing review. Never identify or analyze deliberately hidden players. Browser history may retain URLs. |
| [Counter](../src/counter.rs) and [patch lookup](../src/main.rs) | Read game version and champion metadata. External Data Dragon version fallback and Lolalytics matchup queries. Matchup options may influence a draft. | Verify data rights, allowed timing and whether guidance could confer an unfair advantage. Keep choice with the player. |
| [Dodge](../src/champ_select.rs) | Write gameflow dodge. A legacy fallback may quit the draft or close a verified private room. | Withhold. Affects the room and may incur penalties. Confirmation does not grant permission. |
| [Honor](../src/honor.rs) and [postgame](../src/postgame.rs) | Read ballot, vote completion and phase. Write votes, skip, dismiss or play again. Some are automatic. | Withhold automated voting and progression. An empty terminal ballot alone cannot prove a vote was accepted. |
| [Report review](../src/reports.rs) | Read prior match and reported-player state. Write manually selected intentional-feeding reports after statistical screening. | Withhold. Statistics alone cannot establish intent. Review risk of abusive or erroneous reports. |
| [Builds and runes](../src/builds.rs) | Read item sets and rune pages. Write set replacements and page deletions, including bulk and prefix-based selection. | Review destructive writes and recovery. A prefix can match a manually named page. |
| [Social actions](../src/stats.rs) and [bulk tools](../src/misc.rs) | Write friend, block and invitation actions, bulk friend-request handling and removal of all friends in a selected folder. | Review consent and identity checks. Withhold bulk operations pending explicit approval. |
| [Profile](../src/controls.rs) | Write presence, status, chat connection, appearance, badges, challenge values and displayed rank. | Withhold unapproved display overrides. Displayed values can mislead and do not change competitive rank. |
| [Loot, rewards, Riot ID and refund](../src/misc.rs) | Write disenchant recipes, reward claims and alias changes. Read a store authorization and purchase history. External authenticated refund POST for the first listed transaction. | Withhold. High-impact changes include consumption, account identity and purchases. First listed need not mean most recent. Require an exact item review before any proposed rollout. |
| [Account help](../src/ui/tools.rs) | External browser handoff to Riot authentication for player support. | Verify the intended destination and authorization flow. Never collect sign-in details in F1tExt. |
| [Client tools](../src/controls.rs), [performance](../src/client_performance.rs) | Local and write. Show, minimize, restart, reconnect or close clients. Change performance options, minimap or game/input settings. Export and import backups. Maintenance can close processes and clear logs and cache. | Review process scope, rollback and limits on settings. Withhold destructive maintenance and verify applicable game rules before enabling changes. |
| [Preferences](../src/ui/settings.rs) and [capture](../src/capture.rs) | Local. Save preferences, change size, optionally rename the executable and request Windows capture exclusion. | Review auto-rename and capture behavior explicitly. Neither setting provides security against recording or approval by an anti-cheat system. |

The [local transport](../src/lcu.rs) restricts requests to HTTPS loopback
and disables proxies and redirects. Its local certificate exception does
not authenticate the peer. The [store](../src/misc.rs) uses a separate
HTTPS client and restricts hosts to subdomains of `lol.sgp.pvp.net`.
A network failure after sending can leave the result unknown. Never infer
a completed action from an enabled toggle or repeat an ambiguous write
to obtain a nicer status.

The draft identity guard requires an identified game, unique cells and
explicit visibility before name resolution. It drops stale scout output
and repeats the roster check before displaying results or opening a
search. Missing metadata can suppress names and team lookups. These are
conservative privacy controls. Compatibility with actual client responses
and the acceptability of the feature remain unverified.

## Distribution review

The [project license](../LICENSE) and `Cargo.toml` specify GPL-3.0-only.
The 1.0.0 source version carries no authorization to distribute a new build.
The owner manages Riot review and publication separately from engineering
integration. Before distributing an executable, the maintainer and license
reviewer should check the following.

- **Project and source.** Preserve attribution, license and warranty notices,
  dates of modifications and the applicable interactive legal notices. For
  network distribution under [GPLv3 sections 1, 4–6](https://opensource.org/license/gpl-3-0),
  provide recipients equivalent access to the matching Corresponding Source
  without additional cost, with clear directions alongside the binary.
  Include the preferred form for modification, required interfaces, build
  and installation scripts and non-exempt linked source. Review system
  library and general-purpose tool exclusions individually. Check any
  applicable installation-information duties. Test the offer from a separate
  checkout and preserve access for the relevant distribution period.
- **Dependencies.** The [notice generator](../scripts/lib/notices.ps1)
  uses the actual compiler log and locked archives, including build tools.
  Preserve the [Dear ImGui license](../native/imgui/LICENSE.txt), embedded
  code credits, generated bindings, copyright statements, required notices
  and all terms of conjunctive licenses. Check the Unicode data and the
  legacy slash-separated and dual-license declarations against their actual
  texts. Select compatible alternatives explicitly. Keep the
  [Rust library licenses](https://rust-lang.org/policies/licenses/) and
  the pinned library copyright report alongside the crate inventory.
- **Embedded components.** The [additional ImGui notice](../native/imgui/NOTICE.txt)
  credits [ProggyClean](https://github.com/bluescan/proggyfonts/blob/479694094055b30f09365c6b3cf2c78345719f06/LICENSE),
  [cimgui](https://github.com/cimgui/cimgui/blob/b3dab204e6dee34522553ca73a5941ff7eab8084/LICENSE)
  and the stb headers. Static inspection found both compressed character
  lists from `imgui_draw.cpp` in the local executable. The application
  supplies its own glyph ranges. Review the retained Japanese and Chinese
  tables, [CC BY-SA 2.1 Japan](https://creativecommons.org/licenses/by-sa/2.1/jp/deed.en),
  database rights, applicable historical revisions and compatibility before
  distribution. Attribution alone cannot settle these questions.
- **Static native inputs.** This software is based in part on the work of
  the FreeType Team. Portions are copyright © 1996–2026 The FreeType Project.
  Review the [FreeType Project License](https://freetype.org/license.html)
  option, retain its unmodified text and document the port changes. The
  FreeType port carries build, export and static dependency patches. Check
  the conditional subpixel patch against the selected features. Retain the
  Brotli, bzip2, libpng, zlib and vcpkg notices. Verify the actual source
  revision, static library hashes, recipes and ABI for the shipped build.
- **Windows.** Confirm [Microsoft redistribution rights](https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution)
  for the selected Visual Studio license and linked runtime. The verifier
  uses the static CRT. Exclude Windows fonts and cached atlases, SDKs,
  unrelated binaries, debug files, logs and personal data. Confirm the
  Windows prerequisites, setup, removal and [rollback](unreleased.md#recovery)
  against an independent installation of the final artifact.

### What a private rehearsal proves

[Local verification](local-verification.md#private-archive-verification) can
verify two separate archives. One includes the sealed executable, instructions,
notices and file inventory. The other stages project inputs and selected
instructions, locked archives for the Windows dependency graph, native sources and recipes and the
matching Rust library source for review. Its manifest binds each input to a
digest. External compilers, registry metadata, SDK and a reviewed vcpkg
checkout are still needed. A ZIP round trip alone cannot establish license
compatibility, source completeness or publisher identity.

Keep the evidence private. Review the unpacked files and third-party
archives before making any offer. The locked inputs include upstream
TLS test material, DLL test fixtures, a Windows import library and
prebuilt files in Rust source dependencies. Do not run these fixtures
or offer the staging archive directly to recipients. The final Desktop-linked package still
requires an independent extraction and smoke test on the exact accepted
bytes. Recheck [the remaining gates](autonomous-program.md#remaining-gates)
and the resulting main commit before publishing anything.
