# Workspace folder appearances

The supported interface is the Rune app. Current appearance behavior is recorded in [Rune appearance](rune/appearance.md). The notes below are the retained Tauri-era verification record.

Implements [issue #11](https://github.com/slovakian/opul/issues/11) on the Tauri interface from PR #8, verified at integration commit `a13055a`.

Rust's bundled `src/application/folder-treatments.json` defines 12 treatments. Each saved assignment includes the preset identity, version, and resolved hue, saturation, and brightness. Rendering uses these saved values, so changing the palette cannot change existing appearances.

Allocation favors less-used preset identities. UUID v5 hashes of the workspace ID and preset identity break ties consistently across processes. Migration walks workspace IDs in sorted order and joins the startup checkpoint. Legacy symbols and missing or blank icons receive folder treatments because the Tauri interface renders them as folders. Existing IDs, icons, folders, and downloads are preserved. Snapshots and draft proposals never write state or rebalance assignments.

The Rust draft command returns workspace and folder IDs with a proposed appearance. The dialog retains them through polling and failed saves. Identical submissions also retain their request ID, so a retry after a lost response returns the saved receipt. Selecting another emoji suspends the folder treatment; returning to 📁 restores it. A shared artwork renderer applies filters to the emoji span alone.

Verification on macOS 26.2:

- 95 Rust tests, the TypeScript/production build, and 14 WebKit tests passed.
- State-machine tests cover deterministic migration, balanced allocation, invalid parameters, old checkpoint checksums, one migration checkpoint, reads without writes, restart, creation, replacement Downloads, rename, reorder, and deletion.
- WebKit flows compare the creation preview, sidebar, and heading, including polling and failures before and after a committed save. Save-location triggers use workspace artwork in aggregate tabs and a plain folder icon inside workspace and saved-folder views.
- Inspected all 12 folders at sidebar size in light and dark themes in WebKit and a signed debug Tauri bundle using an isolated library. Native checks also included 🐼, 👀, 🌈, 👩🏽‍💻, and 👨‍👩‍👧‍👦. A separate WebKit matrix exercised all filters on native colored, neutral, eye, skin-tone, and joined artwork.

Run `Scripts/test.sh`, `Scripts/package_app.sh debug`, and `Scripts/smoke_test.sh`. Appearance tests write `test-results/folders-light.png`, `folders-dark.png`, and `native-emoji.png`. If port 1420 belongs to another worktree, run Playwright with a dedicated Vite port and matching base URL. `OPUL_TEST_PORT=1531 Scripts/test.sh` starts an isolated server on that port.

## Existing workspace icons (#12)

Choose **Change icon…** in either workspace menu. The anchored picker holds a local draft: search and selection do not write, selecting an emoji keeps it open, and Cancel, Escape, or an outside click discards it and returns focus to the menu trigger. Save commits the complete Unicode sequence and appearance together. Checkpoint failure keeps the draft open. Retries with unchanged input reuse the request ID, including when the first response was lost after committing.

`SetWorkspaceAppearance` changes only those two fields in the Rust state machine. Names, folders, format, organization, view settings, and downloads remain current. The automatic folder assignment is retained separately from the preference: Automatic, explicit Original, resolved Preset, or resolved Custom parameters. Automatic applies only to 📁; deliberate treatments follow eligible emoji. The shared eligibility rule in `frontend/lib/workspace-appearance.ts` suspends filters and hides color controls for curated exclusions, matching both presentation selectors without changing stored Unicode. Returning to an eligible emoji restores the preference. A previously unassigned workspace gets a frozen Rust proposal when editing begins; it is persisted only when saving a folder, without replacing an already assigned treatment.

The shared controlled picker uses Opul's first-party emoji grid with shadcn Base UI popovers, input groups, buttons, and toggles. Browsing cells always show native colors. `useEffectReducer` owns search, active-cell navigation, selection, data loading, and scroll effects. Rows and columns expose one-based ARIA indices. The grid renders the supported bundled entries directly, with a single roving tab stop and real cell focus. Arrow keys move between cells, Home/End move within a row, Control/Command+Home/End reach the grid boundaries, and PageUp/PageDown move between category starts. Native `scrollIntoView` and CSS scroll margins keep keyboard targets below sticky labels. Pointer movement never scrolls. The picker and icon editor contain no `useState`, `useEffect`, or layout-effect hooks.

The English dataset is bundled from locked `emojibase-data` 18.0.0. Regenerate it with `vpx Scripts/bundle-emoji-data.mjs`; source licenses accompany the data in `src-rune/resources/emoji/`. The local resolver owns its data types and makes no network or storage requests. It probes native color glyphs to determine supported versions and country flags before the picker indexes labels, tags, and Unicode sequences. Search matches all whitespace-separated terms, ignoring case and accents.

Verification adds state-machine checks for atomicity, unrelated settings, validation, retained automatic assignments, frozen proposals, full Unicode, checkpoint failure, restart, and idempotent retry. WebKit flows cover both menus, offline first use, keyboard selection, cancellation and focus, polling, failures, Original and deliberate treatments, presentation variants, eligibility, and accessible controls at the 720×520 minimum, including save errors.

Final automated verification: `OPUL_TEST_PORT=1531 Scripts/test.sh` passed 101 Rust tests (98 core and 3 desktop), the TypeScript/production build, and all 28 WebKit tests. The appearance-command regression first failed on the missing command; the keyboard-scrolling regression first reproduced a clipped active cell, then passed after the renderer correction. Standards and spec reviews have no remaining findings.

## Icons during workspace creation (#13)

The creation dialog initially focuses Name and shows the frozen automatic folder treatment beside it. The icon button opens the same controlled picker used by Change icon. Selection and appearance changes stay in the creation draft. Done, Escape, and clicking back into the form close only the picker and retain choices. Done and Escape restore focus to the icon button. A second Escape cancels creation, as do Cancel and the dialog close button. Reopening starts a fresh draft.

Create workspace commits the draft's emoji, appearance, workspace ID, and folder ID together. A failed submission displays an inline error and keeps the form available. Unchanged retries reuse the request ID, including after a lost success response. Rust checkpoint durability faults still require resolving the storage problem and restarting the app before writes can resume.

WebKit creation flows cover the default path, nested close and Escape, keyboard selection, canceled drafts, polling, retry before and after a committed save, complete Unicode sequences, saved appearance, and focus restoration. The nested picker is bounded and scrollable at the 720×520 minimum window, with accessibility and console checks. A Rust actor test verifies canceled proposals do not write, failed creation checkpoints publish neither field, and both fields survive restart and an idempotent retry.

The integrated color suggestions from #14 also apply to creation. Skin-tone controls and recents (#16) remain a separate follow-up.

## Color suggestions (#14)

Both Change icon and the workspace dialog use the controlled picker. Six unique preset previews show the selected emoji through the shared native artwork renderer. The saved built-in preset is included with its resolved values. Folder suggestions use a deterministic shuffle seeded by the immutable workspace ID; other eligible emoji use a fresh random seed once when the picker opens. Switching emoji, search, selection, polling, and rerenders do not resample either set.

The ghost +6 button reveals the remaining six identities and disappears. The color section reserves its height so expansion does not resize or scroll the emoji grid. When its available space is smaller than its content, it scrolls with the official [shadcn scroll-fade utility](https://ui.shadcn.com/docs/utils/scroll-fade). Keyboard expansion transfers focus to the first revealed option without scrolling. A check and pressed state identify deliberate selections; choosing the automatic look as a preset still records a deliberate preference.

Original, Automatic for folders, Custom, and a saved custom treatment are independent of the six suggestions. Custom starts a resolved preference from the current preview. The saved custom choice remains available after selecting Original or another preset. Excluded emoji hide the entire color section and suspend the preference without deleting it.

The creation dialog now composes the shared picker so suggestions can be selected before creating a workspace. Done, outside click, and inner Escape retain the local appearance draft. Create persists emoji and appearance together, using the frozen workspace ID and automatic assignment. Canceling the outer dialog discards its draft.

Tests in `tests/ui/color-suggestions.spec.ts` cover unique sampling, saved presets, per-opening sampling, polling stability, expansion, selection/focus/scroll, deliberate preferences, eligibility, saved custom restoration, creation/retry, and minimum-window accessibility. Existing actor tests verify checkpoint durability and process restart; WebKit reopening tests start a fresh page from the saved snapshot. Screenshots are written under `test-results/color-suggestions-*.png`.

Final #14 verification on macOS: 101 Rust tests, TypeScript/production build, and 36 WebKit tests passed. Standards and Spec reviews have no remaining findings. The six-suggestion regression failed before implementation and passes afterward. `Scripts/package_app.sh debug` and `Scripts/smoke_test.sh` passed with strict bundle signature and icon checks. Native app inspection used an isolated library and confirmed all twelve folder and multicolored rainbow previews, preset selection, creation, saved resolved values, and reopening after process restart.

For machines with limited resources, run the checks sequentially with `CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 cargo test --workspace`, `vp run build`, and `OPUL_TEST_PORT=1541 vp run test --workers=1`.

## Integrated creation verification

After integrating PR #8's color-suggestions commit `3872c9f`, all 102 Rust tests (99 core and 3 desktop), the TypeScript/production build, and 42 WebKit tests pass. `Scripts/package_app.sh debug` and `Scripts/smoke_test.sh` pass with strict bundle signature and icon checks and an isolated native launch connected to Rust. Standards and Spec reviews have no remaining findings.

The creation regression first failed because the shared picker was absent. A full run then exposed a stale appearance callback restoring an earlier emoji. Emoji and appearance updates now apply to the latest draft, including color suggestions. The retry flow verifies the selected Unicode sequence before closing the picker and after saving. The keyboard scrolling test waits for the virtualized grid's single active cell before checking that it is fully visible.

## Custom treatments (#15)

Custom replaces browsing with a large native emoji preview and Hue, Saturation, and Brightness sliders. Initial values are resolved from the actual preview, including automatic folder assignments, presets, Original, and saved custom parameters. The back arrow restores browsing and focuses Custom, keeping the draft, search, emoji scroll, suggestion order, and expansion. The browsing tree stays mounted, invisible and inert in the same grid area, so its session is not resampled and its viewport dimensions and scroll position remain intact.

Slider changes update the local draft and artwork filter. They do not call Rust, write storage, or animate the treatment. Save or Create workspace persists the resolved parameters through the existing atomic commands. Cancel and Escape discard existing-workspace edits; inner dismissal during creation retains them until Create or outer Cancel. Excluded emoji hide color controls and suspend the saved preference; selecting an eligible emoji restores it.

The sliders use the official shadcn Base UI component, with visible labels, keyboard operation, and focus rings. Entry focuses Hue after Base UI positions the thumb. Both picker entry points suppress open/close animations under reduced motion, and slider focus transitions also respect that preference. The custom section scrolls within the bounded picker when needed, leaving save actions usable. Slider ranges match Rust validation: hue 0–359, saturation 0–1000, brightness 50–150. These values are not displayed as numeric controls or readouts.

`tests/ui/custom-treatment.spec.ts` covers entry, initialization, back navigation, pointer dragging without persistence, polling, keyboard edits, failure/retry, cancellation, creation, exclusions, all workspace surfaces, fresh-page reopening, minimum-window accessibility, and reduced motion. The Rust actor test `resolved_custom_treatment_survives_restart_for_eligible_and_excluded_emoji` checks exact custom values across checkpoint recovery and idempotent retry for folders, multicolored emoji, Unicode sequences, and excluded emoji.

Validation passed: 103 Rust tests, TypeScript/production build, and 48 WebKit tests. The Custom-mode regression failed before implementation because browsing remained visible. Standards and Spec reviews have no remaining findings. Signed debug packaging and isolated native smoke tests also passed.

Native inspection used an isolated library and the macOS accessibility tree. The three named sliders changed the live artwork without changing the checkpoint; Back retained their values, Save persisted exactly hue 187, saturation 401, and brightness 109, and the restarted process restored those values and matching artwork in the sidebar, heading, and picker. Cancel preserved the saved treatment. WebKit additionally exercised pointer dragging, excluded emoji, creation, minimum-window layout, and emulated reduced motion. The native system motion preference was not changed during validation.

## Skin tones and recently saved emoji (#16)

The shared picker offers named skin-tone toggles only when the selected emoji's bundled metadata lists supported variants. Each toggle chooses the complete native Unicode sequence, including modifiers and joiners. Tone changes remain in the local draft. Search, color suggestions, Custom and Back retain that choice. Emoji without tone variants have no skin-tone controls.

Rust records the latest 24 successfully saved emoji, newest first and deduplicated by exact Unicode sequence. Creation and appearance-save events update this list in the same checkpoint as the workspace. Failed writes, canceled proposals, renames, bootstrap folders, and polling do not add entries. Unchanged request retries return their receipt without changing recent order. Empty history is omitted when serializing, preserving checksums of older checkpoints.

Recently used appears before ordinary categories in the same bounded first-party grid. Entries preserve their saved tone and sequence, use the offline bundled search metadata, and pass native support filtering. A browsing session freezes its recent list so polling cannot move choices or reset search and scroll.

`tests/ui/skin-tones-recents.spec.ts` covers supported controls, keyboard tone selection, search and Custom/Back, cancellation, creation and editing failures, lost responses, retries, deduplication, recent ordering and storage cap, Unicode aliases, fresh-page reopening, and minimum-window accessibility. Actor tests verify actual checkpoint failures, bounded storage, creation and appearance saves, full process recovery, and idempotent retry. The new regressions initially failed on the missing tone control and missing persisted history.

Final validation: `OPUL_TEST_PORT=1546 CARGO_BUILD_JOBS=2 Scripts/test.sh` passed 105 Rust tests, TypeScript/production build, and all 55 WebKit tests. Changed TypeScript files pass Prettier, and Standards and Spec reviews have no remaining findings. Signed debug packaging and isolated native smoke checks passed.

Native accessibility flows saved 👩🏽‍💻 while editing and created a workspace with 👍🏿, verified exact checkpoint sequences and recent order, canceled another tone change, and restarted the full process. The reopened picker restored the selected tone and both recent choices with descriptive names and matching native artwork. The native system motion preference was not changed; WebKit used reduced motion.
