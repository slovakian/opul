# Rune Download details sheet

Issue [#110](https://github.com/slovakian/opul/issues/110) replaces the persistent right-hand inspector with a modal sheet that enters from the right. It builds on the production [direct-file shell](direct-download.md), [library navigation](navigation.md), [library composition](library.md), [Workspace destinations](workspaces.md) and [Download effects](effects.md). Torrent peers, seeds, ratio, files and trackers remain [#112](https://github.com/slovakian/opul/issues/112).

Clicking a Download's name and status opens live details. Pause, Resume, Cancel, Retry and Remove on the row stay independent actions. The sheet overlays the list at 320 points, matching the baseline inspector width, without narrowing or reflowing the rows. A blurred application layer and backdrop scrim sit behind it. Reduced motion, from the app toggle or the OS, skips the spatial slide and blur while the sheet still opens.

The owned `sheet`, `dialog` and `popover` primitives in `src-rune/src/components.rs` follow shadcn/Base UI dismissal: named title, close control, focus trap, Escape, consumed outside click, and nested popups closing before the sheet. Production code still has no Rune-kit dependency. [Attribution](../../src-rune/NOTICE.md) records the copied construction.

The sheet keeps source, format, progress, workspace, save location, speed, ETA, error text, capability-gated transfer actions, Copy source and Show in Finder. Progress uses the owned #109 bar, stretched to the sheet width, with the same live status mapping as the library rows. Copy uses Rune's clipboard request. Reveal records the output path in tests and headless runs; a native macOS build uses `open -R`, and other hosts open the parent folder. Live projections update the open sheet. If the selected Download disappears, the sheet closes, stale commands are ignored, and focus returns to the Download row when it is still visible, otherwise to All.

## Verification

```sh
CARGO_INCREMENTAL=0 CARGO_BUILD_JOBS=2 \
  cargo test --locked -p opul-rune -- --test-threads=1
```

The Rune journeys use temporary data and download directories, loopback HTTP and the real core. They cover overlay geometry, list width, application blur, inert background controls, consumed outside clicks, nested Escape, Close, focus containment, restoration after the selected row disappears, live copy/reveal, missing selection, and the owned sheet/dialog/popover fixture. Scripted clicks wait until the named control is on-screen and actually receives the pointer, including after list layout motion.

Isolate a native run the same way as the direct-file shell:

```sh
OPUL_RUNE_DATA_DIR="$PWD/.build/rune/manual/data" \
OPUL_RUNE_DOWNLOAD_DIR="$PWD/.build/rune/manual/Downloads" \
  '.build/rune/Opul Rune.app/Contents/MacOS/opul-rune'
```

## Validation record

Checked on Linux with rustc 1.99.0 after rebasing onto #109. Headless Rune tests passed 47/47, including the five details-sheet journeys and the earlier navigation, recovery, library, Workspace, effects and direct-file journeys. `vp install`, `vp check`, `vp exec tsc --noEmit`, `vp test` (107 tests), `cargo fmt --all --check`, strict Rune Clippy (`-D warnings`) and 207 `opul_core` tests passed. `python3 Scripts/check-rune-effects.py` could not recapture timed GPU `--snap` frames on this host because no graphics adapter was available; the existing #109 headless effect journeys still passed. The Tauri desktop crate did not compile on this host because GTK 3 development files are absent.

This host cannot establish native macOS backdrop material, Finder reveal, the system clipboard, VoiceOver, or a packaged `.app` run. Those remain #118 acceptance work. Headless coverage does establish semantic overlay, blur amount, clipboard request, recorded reveal path, and consumed dismissal.
