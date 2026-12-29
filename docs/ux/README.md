# Interface review

**OFFSCREEN/SYNTHETIC** throughout. The images use the application's own
Direct3D 11 render buffer at 765 × 560, simulated 100% scale. The fixture
supplies every name, patch number, action result and error. No account,
monitor capture, display scaling change or desktop input was involved.
Open an image to inspect the full-size frame.

| View | Before | After |
| --- | --- | --- |
| Match history | [![Old Stats screen](before-stats.png)](before-stats.png) | [![Stats with a match-selection prompt and recent player filter](../stats-765.png)](../stats-765.png) |
| Lobby | [![Old Game screen](before-game.png)](before-game.png) | [![Lobby and bots separated from Draft and postgame](../game.png)](../game.png) |
| Champion select | [![Old Draft screen](before-draft.png)](before-draft.png) | [![Draft, Counter, swaps and team lookup](../draft.png)](../draft.png) |

The old Game page presented three phases at once. Its replacement selects
the relevant panel on a phase change and keeps all three available. The
larger text shows fewer rows at once in Stats. Scroll for the rest. Tab
navigation stays visible while the page moves.

## Reading and recovering

Selecting a match brings its team totals and player rows into view. The
number and champion identify the selection, even without color.

![Selected match in the scrolled Stats view](match.png)

A failed request has a retry action. An empty history says no matches were
returned. Refreshing clears a previously selected detail.

![Failure with an explicit Retry history button](retry-history.png)

A saved preference is separate from Windows accepting a request or reading
it back. This example simulates a successful request with unknown readback.
Treat the window as potentially visible in recordings.

![Capture requested with unavailable readback](settings-state.png)

The exit fixture shows the dialog by itself. **Cancel** is the default.
Choose **Retry save** after fixing the cause. **Exit without saving** loses
the unsaved edits. This is a synthetic read-only error.

![Save failure with Retry save, Cancel and Exit without saving](exit-recovery.png)

## Review before deleting

Searching filters what you see. **Delete all** and **Delete imported** can
include hidden entries. In this example the search for “Practice” hides
one of the two matching rune pages. The dialog lists all three targets.
Check the account and the names. The prefix rule can include a page you
named yourself. Use **Cancel** or Escape if any entry is unexpected.

![Confirmation lists the item set and both rune pages, including the hidden match](build-review.png)

## Reproduction

The earlier frames use the pre-redesign production views on `b5c443b` with
the Phase A hidden renderer under development. The input manifest digest was
`BFA505A58C8E32B55F2BA757776D66ADAA334EB46929EDEAAC5D471A217D4DE6`.
Eleven of the 14 current frames retain the clean
`b6c312f191fb0314abbac3c4dd0bd5afee6d2609` debug build, manifest
`C9E8E9041105217CCDFF936104F4E7669B588260CD5C72759B135CBC2A87C090`.
The [Tools](../misc.png) frame was updated in
`71ae4257ff225b25efcf1e67a280df333cf40024`. They came from an incremental
debug preview on the working tree, manifest
`B688387BB73AAFF81E85BD67AD628AFA37656FD069981C89C9861D58609720A8`.
The [Settings](../settings.png) and [capture state](settings-state.png)
frames show the new 1.0.0 version in About. Both came from the hidden
DX11 development fixture, input manifest
`46CA3C743AEC06880117318B033B2C7A10B4C2DF9E520B45DBBC97B3D806B4F0`.
These are visual comparisons. For sealed release-profile verification use
[the offscreen matrix](../local-verification.md#offscreen-rendering) and
the separately reserved [Desktop suite](../local-verification.md#desktop-coordination).

[Back to the application guide](../../README.md)
