# F1tExt for Windows · 1.0.0 source candidate

[Visual changes](ux/README.md) · [Usage](../README.md) · [Qualification](autonomous-program.md)

## What changed

- **Navigation** keeps connection, player, patch and preference status visible.
  Use Ctrl and the number of a visible tab. **Info** is now **Player search**.
  **Misc** is now **Tools**.
- **Stats** shows loading, empty, unavailable and previously loaded results
  separately. The match number identifies the retry target without a full refresh.
- **Game** follows the active phase. The lobby, champion select and postgame
  panels remain directly accessible. Builds and runes stay available in all
  three. Reports require a deliberate selection and submission. A ready
  check can also be accepted manually. Game shows the accepted state
  separately from the result of the automatic request.
- **Draft privacy** requires explicit visibility and a consistent roster
  before teammate lookup. Scout results clear when the draft changes or
  the current state becomes unavailable. Clients that omit the game ID
  or visibility information can show fewer names. The team search help
  explains what goes to a third-party site.
- **Builds and runes** shows the names marked for deletion, including
  hidden matches and manually named pages that fit the import rule. A changed
  or ambiguous entry needs review before it can be removed.
- **Settings** distinguishes a saved capture preference from an accepted
  request and an observed Windows setting. A failed save on exit offers
  retry, cancellation or explicit discard. Import reports game and input
  settings separately when a request fails or the outcome is unknown.
  A reminder to check interrupted imports stays available until you
  dismiss it or close F1tExt, even if the client disconnects.
  The minimap control needs a fresh reading after a write.
- **Safety** checks player and room identity again before sensitive actions.
  An acknowledgement does not guarantee a changed state. Ambiguous outcomes
  must be checked in the client before any further action.
  The Dodge and refund prompts explain the private-room fallback and the
  first-listed purchase rule. Unknown startup options now fail closed.
- **Rendering** uses denser common Latin glyphs and retains the rest of the
  atlas. The first start after upgrading can rebuild the local font cache.
  DX11 and OpenGL use matching clip boundaries at fractional scales.

## Before any rollout

No 1.0.0 binary has been published. Do not substitute the earlier release or
its test results for this build. Offscreen examples use synthetic data.
Review [automation, account actions, League Client API use, registration
and redistribution obligations](release-review.md). Confirm both renderers on an isolated Windows
desktop, monitor transitions, recording behavior, idle performance and
authorized real-client compatibility. Windows capture exclusion is best effort.
No anti-cheat safety claim is made.

## Recovery

Keep the last approved executable and its digest separate. With the application
closed, retain a private copy of `%APPDATA%\F1tExt` before testing an upgrade.
If a save fails, cancel the exit and preserve any malformed original file.
Stop using the candidate on unexpected behavior. For rollback, restore the
approved binary and the matching local backup if necessary. Reverting local
files cannot undo actions already accepted by the client. For source rollback,
review and revert the integration through a normal PR. Preserve all evidence
and never rewrite published history.
