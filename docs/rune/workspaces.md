# Rune Workspaces, Saved Folders, and destinations

Issue [#105](https://github.com/slovakian/opul/issues/105) builds on the production [direct-file shell](direct-download.md), [library navigation](navigation.md), [library recovery](recovery.md), and [library composition](library.md). Soft Edge remains the default look.

The production Rune shell now creates, renames, and deletes Workspaces through the existing atomic core commands. Deleting the last Workspace opens a replacement form and sends the replacement with the delete. Rename keeps the current default Saved Folder and format. Create uses the core draft identity, Best format, and Automatic organization. The create and edit dialogs share the emoji and color picker from [#106](appearance.md).

Saved Folders can be added from the sidebar **Add Saved Folder…** control and from the destination picker’s **Add new location…**. Both use the native folder dialog. Sidebar additions wait for a matching receipt and a snapshot that contains the new folder, then navigate to it. Destination additions keep the current view and set a temporary destination. Choosing an already-saved path does not write again. Picker cancellation leaves the previous view and destination unchanged. A second dialog request while one is open reports the failure and does not add a folder.

The destination control shows the resolved contextual or temporary destination. Workspace views use the default folder; folder views use that folder. Aggregate views use the sole Workspace, a saved automatic Workspace, or **Choose…**. Submitting with **Choose…** opens a confirmation dialog. The optional automatic-Workspace checkbox writes `destination-preferences.json` in the Rune data directory and starts the Download only after that save succeeds. A failed write keeps the confirmation, URL draft, and Retry path. Temporary choices survive later submissions in the same view and reset on navigation. Settings UI for aggregate policy lives in [settings.md](settings.md).

Folder default changes and removals settle only after the core snapshot confirms them. Removing the selected folder returns to the Workspace. Returning from two folders to one restores the simple sidebar row. Confirmed Workspace deletion normalizes missing locations. Stale receipts and older projections cannot replace newer UI state.

Owned form, dialog, popover, and menu primitives handle keyboard focus, Escape, and nested dismissal. Destination preferences stay in a separate file from #104’s `navigation-preferences.json`.

## Verification

```sh
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=2 \
  cargo test --locked -p opul-rune
```

The production Rune runtime tests dispatch pointer and keyboard input against the real core and isolated temporary libraries. Journeys cover:

- create, rename, last-Workspace replacement, retained default folder and format, and a fresh process
- sidebar and destination folder addition, default choice, temporary destination submission, picker cancellation, and destination-add view preservation
- two-to-one folder removal and selected-folder fallback after the core confirms disappearance
- aggregate **Choose…** confirmation, automatic Workspace persistence, and a fresh process
- failed destination-preference writes that keep the draft, then Retry
- destination picker Escape/focus restoration, overlapping picker failure, rejected create that keeps draft identity, and a corrected retry

Linux headless Rune checks are the coverage for this ticket. Native macOS NSOpenPanel, signed-bundle, VoiceOver, physical Intel, and macOS 13 runs need a Mac; this Linux host has neither. Those remain #118.

## Validation record

Verified on Linux x86_64 with rustc 1.99.0. `vp install`, `vp check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy passed. Core tests passed 207. Rune tests passed 35, including the six organization journeys above and the existing navigation, recovery, library and direct-file journeys.

macOS bundle runs, VoiceOver, physical Intel and macOS 13 remain unverified here. The Tauri desktop crate was not executed on this Linux host.
