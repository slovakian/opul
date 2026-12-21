# Rune Settings, preferences, menus, and shortcuts

Issue [#113](https://github.com/slovakian/opul/issues/113) builds on the production [direct-file shell](direct-download.md), [library navigation](navigation.md), [library recovery](recovery.md), [library composition](library.md), [Workspace destinations](workspaces.md), [Download effects](effects.md), [details sheet](details-sheet.md) and [torrent intake](torrents.md). Soft Edge remains the default look. Quiet Line and Inset Panel stay user-selectable. Tools now live in [#114](tools.md).

Settings live in `settings.json` inside `OPUL_RUNE_DATA_DIR`. That file is independent of `navigation-preferences.json`, `library-preferences.json` and `destination-preferences.json`. The command worker is the sole disk writer. A missing file uses Soft Edge, system appearance, Cards, Reduce motion off, and the current Tauri download/torrent defaults.

## Appearance and motion

The toolbar look, Cards/Minimal and Reduce motion controls apply immediately and persist. Settings Appearance drafts the same choices until **Save changes**. Light, dark and system appearance apply from the saved theme. Effective reduced motion is the app preference or the OS request; turning the app option off does not restore animation while the OS still asks for reduced motion. Look changes keep the #109 row effects, Download state, focus and completion history. The #110 details sheet keeps the same owned progress bar and reduced-motion contract.

## Settings organization

The Settings dialog keeps the current Appearance, Downloads, Torrents, Workspaces, Tools, Updates and About sections. Downloads exposes aggregate destination policy, concurrent media downloads, and bandwidth limits. Those limits apply as soon as they are saved. Torrents exposes DHT, connection limits, and listen-port or random-port behavior; those connection changes take effect on the next launch. Workspaces keeps Remember / Start collapsed for the next launch. Tools shows the five exclusive video-tools states from [#114](tools.md). Updates is implemented by [#117](https://github.com/slovakian/opul/issues/117) and documented in [updates](updates.md).

Save validates concurrent downloads 1–32, maximum connections 1–10000, and a listen port other than 0 when the port is not randomized. A failed write keeps the draft and offers Retry. A stale Settings draft does not replace a live automatic-Workspace choice, live expansion startup, or per-view display preferences.

## Menus and shortcuts

The production app registers **New Download…** (Command-N), **Settings…** (Command-comma), **Find…** (Command-F) and **Check for Updates…**. Command-N focuses the intake field. Command-comma opens Settings. Command-F closes Settings or the details sheet if needed and focuses `library-search`. Check for Updates opens Settings ▸ Updates and starts a manual check. Headless Runtime tests dispatch those shortcuts through the same `on_key` path. Linux native menu bars return Unsupported; macOS menu-bar clicks remain a packaged check.

## Verification

```sh
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=2 \
  cargo test --locked -p opul-rune
```

The production Rune runtime tests use isolated temporary libraries. Journeys cover:

- Soft Edge default, live look/Cards/Minimal/Reduce motion persistence, and a fresh process
- Settings save of theme, destination-independent download limits, torrent connection fields, and Workspaces startup
- independent navigation, library and destination preference files
- invalid listen-port rejection, atomic write failure, retained session choices, and Retry
- a stale Settings draft that does not replace a live automatic Workspace
- Command-N, Command-comma and Command-F focus
- persisted Reduce motion and the OS request still suppressing #109 sheen

Linux headless Rune checks are the coverage for this ticket. Native macOS menus, dialogs, window controls, VoiceOver, physical Intel and macOS 13 remain #118.

## Validation record

Verified on Linux x86_64 with rustc 1.99.0 after rebasing onto #111 at `a13cd31`. `vp install`, `vp check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy passed. Core tests passed 207. Rune tests passed 64, including the five Settings journeys, four Settings unit tests, the eight torrent journeys, the five details-sheet journeys, the seven effect journeys, and the earlier navigation, recovery, library, Workspace and direct-file journeys.

`python3 Scripts/check-rune-effects.py` could not recapture timed GPU `--snap` frames on this host because no graphics adapter was available. Headless effect journeys still passed, including persisted Reduce motion and an OS request that continues to suppress sheen after the app option is turned off. Headless `--script` menu capture also needs a GPU adapter; Runtime tests dispatch Command-N, Command-comma and Command-F through the same `on_key` path and assert Settings dialog labels.

This host cannot establish native macOS menu-bar clicks, NSOpenPanel, window controls, VoiceOver, a packaged `.app` run, physical Intel or macOS 13. Those remain #118.
