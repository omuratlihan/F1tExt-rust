# F1tExt changes

## 1.0.0 · Source version

See [PR #3](https://github.com/omuratlihan/F1tExt-rust/pull/3) for engineering
verification. The repository owner controls public distribution.
Native fixture tests and live compatibility are separate qualification steps.

### Using the application

- Find connection, identity and save status above the scrolling content.
  Use Ctrl and a visible tab number to move between pages.
- Review match history, rank, details and previous teammates in Stats.
  Delayed results stay with the correct account and match.
- Access lobby controls, bots, Draft, Counter, postgame and builds from
  Game. Draft lookups require a current, explicitly visible roster.
- See which request failed during a settings import and when a fresh
  minimap reading is required. Retry failed saves, cancel closing or
  explicitly discard pending changes. Capture exclusion remains best effort.
- Settings recovery messages use `%APPDATA%\F1tExt\config.JSON` so a
  screenshot of the error does not expose the Windows profile directory.
- Check the exact targets of build deletion and the scope of account
  actions. Observe ready-check acceptance separately from the request
  result. An uncertain write can still have taken effect.

### Engineering

- Keep the Rust workers, Dear ImGui, DX11, OpenGL and static FreeType.
  The separate egui Stats experiment stays outside the production build.
- Read the application version in Settings, Windows file details or with
  `--version`. These values come from the Cargo package version.
- Verify the locked build, offline render pairs, package metadata and
  private source inputs. Native fixtures require an exclusive session.

See the README for setup, the [verification guide](docs/local-verification.md)
for offline commands and [recovery notes](docs/unreleased.md#recovery)
for rollback. [Owner review](docs/release-review.md) covers live use,
third-party data and distribution rights.
