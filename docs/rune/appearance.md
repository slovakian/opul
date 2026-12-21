# Rune Workspace emoji and color appearances

Issue [#106](https://github.com/slovakian/opul/issues/106) builds on the production [Workspace dialogs](workspaces.md), [library composition](library.md), [details sheet](details-sheet.md), [torrent intake](torrents.md), [Settings](settings.md), and the Tauri [appearance contract](../workspace-appearances.md). Soft Edge remains the default look.

Create, edit, and **Change icon…** share one native picker and one artwork renderer. The picker uses the bundled emojibase 18 English catalog in `src-rune/resources/emoji/`, with retained `LICENSE-emojibase` and `LICENSE-frimousse`. Search matches labels, tags, aliases, and Unicode sequences after NFKD accent folding. Category jumps, an 8-column grid, and arrow/Home/End/Page keys move the active cell. Linux filters the catalog with `fc-list` charset probes against an installed color-emoji font. If that probe is unavailable, the bundled catalog stays intact.

Sidebar rows, Workspace headings, destination groups, the create/edit icon button, and picker previews all render the same emoji and resolved treatment. The pinned Rune revision has no CSS `hue-rotate` / `saturate` / `brightness` filters, so artwork records the exact hue, saturation, brightness, and preset identity on the element label. Saved treatment values still persist through the core.

Automatic folder assignment stays frozen on the Workspace. Original, all twelve preset identities, six frozen suggestions plus **+6**, Custom sliders, Back, eligibility exclusions, and suspended-preference restoration follow the Tauri baseline. Local picker changes stay in the draft. Create commits emoji and appearance together through `create_workspace`. Existing-Workspace **Change icon…** commits both fields through `set_workspace_appearance`. Edit saves appearance first, then renames with a distinct request ID when the name also changed. Unchanged retries reuse the request ID. Nested Escape, outside dismissal, and Done close only the picker and restore focus; a second Escape cancels creation.

Skin-tone controls and recently saved emoji remain [#107](https://github.com/slovakian/opul/issues/107). Existing tone sequences still display and save exactly.

## Verification

```sh
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=2 \
  cargo test --locked -p opul-rune
```

The production Rune runtime tests dispatch pointer and keyboard input against the real core and isolated temporary libraries. Journeys cover:

- bundled offline search, complete Unicode sequences, keyboard grid movement, and retained licenses
- shared create/edit picker artwork, frozen suggestions, Original/Automatic, and process restart
- Change icon drafts, cancel, custom sliders and Back, eligibility exclusions, saved custom restoration, and restart
- nested Escape/focus restoration, failed create that keeps draft identity, unrelated updates, minimum window, and reduced motion

Linux headless Rune checks are the coverage for this ticket. Native macOS canvas probing, signed-bundle, VoiceOver, physical Intel, and macOS 13 runs need a Mac; this Linux host has neither. Those remain #118.

## Validation record

Verified on Linux x86_64 with rustc 1.99.0. `vp install`, `vp check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy passed. Core tests passed 207. Rune tests passed 73, including the four appearance journeys above and the existing navigation, recovery, library, Workspace, effects, details, torrent, Settings and direct-file journeys.

The pinned Rune revision cannot apply CSS hue/saturation/brightness filters, so artwork records the resolved treatment on each surface while the core stores the exact values. Linux native support uses `fc-list`; macOS canvas probing remains unverified here. Skin tones and recents remain #107. macOS bundle runs, VoiceOver, physical Intel and macOS 13 remain unverified here.
