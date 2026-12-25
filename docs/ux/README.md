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

## Reproduction

The earlier frames use the pre-redesign production views on `b5c443b` with
the Phase A hidden renderer under development. The input manifest digest was
`BFA505A58C8E32B55F2BA757776D66ADAA334EB46929EDEAAC5D471A217D4DE6`.
The current frames come from the clean `5f1b9935de2552d358e3c66b605f1c4fdf9b3b26`
debug build, manifest
`4997780B068AAB7D45C37BBEDDFEA4DAB33A0446E22B93D60AD5AF9C8B421B65`.
These are visual comparisons. For sealed release-profile verification use
[the offscreen matrix](../local-verification.md#offscreen-rendering) and
the separately reserved [Desktop suite](../local-verification.md#desktop-coordination).

[Back to the application guide](../../README.md)
