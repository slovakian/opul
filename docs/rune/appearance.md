# Rune Workspace emoji and color appearances

Issues [#106](https://github.com/slovakian/opul/issues/106) and [#107](https://github.com/slovakian/opul/issues/107) build on the production [Workspace dialogs](workspaces.md), [library composition](library.md), [details sheet](details-sheet.md), [torrent intake](torrents.md), [Settings](settings.md), and the Tauri [appearance contract](../workspace-appearances.md). Soft Edge remains the default look.

Create, edit, and **Change icon…** share one native picker and one artwork renderer. The picker uses the bundled emojibase 18 English catalog in `src-rune/resources/emoji/`, with retained `LICENSE-emojibase` and `LICENSE-frimousse`. Search matches labels, tags, aliases, Unicode sequences, and supported skin-tone sequences after NFKD accent folding. Category jumps, an 8-column grid, and arrow/Home/End/Page keys move the active cell. Linux filters the catalog with `fc-list` charset probes against an installed color-emoji font. If that probe is unavailable, the bundled catalog stays intact.

Sidebar rows, Workspace headings, destination groups, the create/edit icon button, and picker previews all render the same emoji and resolved treatment. The pinned Rune revision has no CSS `hue-rotate` / `saturate` / `brightness` filters, so artwork records the exact hue, saturation, brightness, and preset identity on the element label. Saved treatment values still persist through the core.

Automatic folder assignment stays frozen on the Workspace. Original, all twelve preset identities, six frozen suggestions plus **+6**, Custom sliders, Back, eligibility exclusions, and suspended-preference restoration follow the Tauri baseline. Local picker changes stay in the draft. Create commits emoji and appearance together through `create_workspace`. Existing-Workspace **Change icon…** commits both fields through `set_workspace_appearance`. Edit saves appearance first, then renames with a distinct request ID when the name also changed. Unchanged retries reuse the request ID. Nested Escape, outside dismissal, and Done close only the picker and restore focus; a second Escape cancels creation.

Named skin-tone controls appear only when the selected emoji's bundled metadata lists supported variants that this host can present. Default plus the five named tones choose the complete Unicode sequence. Tone changes stay in the local draft through search, color suggestions, Custom, and Back. Emoji without supported variants have no skin-tone group.

The core records the latest 24 successfully saved emoji, newest first and deduplicated by exact Unicode sequence. Creation and appearance saves update that list in the same checkpoint as the Workspace. Failed writes, canceled drafts, and unchanged request retries do not reorder it. Recently used appears before ordinary categories. Entries keep their saved tone and sequence, use the offline search metadata, and pass native support filtering. Each browsing session freezes its recent list so a later snapshot cannot move choices or reset search.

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
- named skin-tone controls, local tone drafts through search/Custom/cancel, and frozen recents during an open session
- failed save, lost-response retry, creation retry, recent search/keyboard selection, the 24-item history bound, minimum-window search and save, and fresh-process restoration of tones and recents

Linux headless Rune checks are the coverage for these tickets. Native macOS canvas probing, signed-bundle, VoiceOver, physical Intel, and macOS 13 runs need a Mac; this Linux host has neither. Those remain #118.

## Validation record

#106 was verified on Linux x86_64 with rustc 1.99.0. `vp install`, `vp check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy passed. Core tests passed 207. Rune tests passed 73, including the four appearance journeys above and the existing navigation, recovery, library, Workspace, effects, details, torrent, Settings and direct-file journeys.

#107 was verified on Linux x86_64 with rustc 1.99.0 after rebasing onto #114 at `0ec88d6`. `vp install`, `vp run check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy (`-D warnings`) passed. Core tests passed 207. Rune tests passed 108, including the ten appearance journeys above and the existing navigation, recovery, library, Workspace, effects, details, torrent, torrent-details, Settings, updates, video-tools and direct-file journeys.

The pinned Rune revision cannot apply CSS hue/saturation/brightness filters, so artwork records the resolved treatment on each surface while the core stores the exact values. Linux native support uses `fc-list`; macOS canvas probing remains unverified here. macOS bundle runs, VoiceOver, physical Intel and macOS 13 remain unverified here.
