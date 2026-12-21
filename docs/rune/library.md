# Rune library composition

Issue [#108](https://github.com/slovakian/opul/issues/108) builds on the production [direct-file shell](direct-download.md), [library navigation](navigation.md) and [library recovery](recovery.md). Soft Edge remains the default look. Quiet Line and Inset Panel stay selectable in the current process.

The library toolbar searches Download names and source URLs, then applies the baseline status filters. Search and filters operate over the selected All, In progress, Completed, Workspace or Saved Folder location. They do not change Download ownership or the destination used for the next submit. Navigating to another location resets the status filter to All and keeps the current query. In progress and Completed hide the status filter and force the matching effective filter.

Sort, group, list and table choices follow the current frontend baseline: Date added, Name, Status and Source; no grouping, Status, Save location, File type and Source; List or Table. Cards and Minimal remain independent of those per-view choices. Shared owned list and table primitives render the rows. Empty libraries read **No downloads yet**. A location that hides existing Downloads reads **No Downloads in this view.** A search or status filter with no matches reads **No matching downloads**.

## Display preferences

Aggregate All, In progress and Completed views store layout, sort and grouping in `library-preferences.json` inside `OPUL_RUNE_DATA_DIR`. Workspace and Saved Folder views use the core `set_workspace_view` command, matching the existing per-Workspace display contract. Navigation expansion stays in `navigation-preferences.json`. The command worker performs the disk I/O; the UI never writes these files.

A delayed preference read keeps choices made in the current session. A failed read or write leaves the current layout, sort and grouping in place and offers **Retry display preferences**. Retry writes the latest desired values. Search and navigation stay session state, matching the baseline. Look, card/minimal list style, and the explicit Reduce motion setting remain local until [#113](https://github.com/slovakian/opul/issues/113) persists Settings. Effective reduced motion is the app toggle or the OS request.

Look switching applies immediately through the owned row and surface tokens. It keeps Download identity and state, the search query, the current location, scroll position, keyboard focus on the control the person is using, and the URL draft. Switching looks does not submit or restart a Download.

## Verification

```sh
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=2 \
  cargo test --locked -p opul-rune
```

The production Rune runtime tests dispatch pointer and keyboard input against the real core and isolated temporary libraries. The journeys cover:

- search and status filters that keep location and destination
- sort, group, list, table, Cards and Minimal with stable `download-{id}` keys
- per-view preference relaunch, a real atomic-write failure, retained session choices, and Retry
- Soft Edge default look switching across Quiet Line and Inset Panel, including reduced motion
- narrow-window search, empty matching results, and Escape dismissal of the view menu
- a live telemetry update and a 500-row library that keep search focus, query and row identity

Linux headless Rune tests are the coverage for this ticket. Native macOS packaging, accessibility automation and `--snap` captures need a Mac and a GPU adapter; this Linux host has neither. Those remain #118.

## Validation record

Verified on Linux x86_64 with rustc 1.99.0. `vp install`, `vp check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy passed. Core tests passed 207. Rune tests passed 29, including the six library journeys above and the existing navigation, recovery and direct-file journeys.

macOS bundle runs, VoiceOver, physical Intel and macOS 13 remain unverified here. The Tauri desktop crate was not executed on this Linux host. Saved look, list style, Reduce motion, Settings, Command-F and native menus remain #113.
