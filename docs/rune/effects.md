# Rune Download progress effects

Issue [#109](https://github.com/slovakian/opul/issues/109) builds on the production [direct-file shell](direct-download.md), [library navigation](navigation.md), [library recovery](recovery.md), [library composition](library.md) and [Workspace destinations](workspaces.md). Soft Edge remains the default look. Quiet Line and Inset Panel stay selectable in the current process.

Owned progress, shimmer, crossfade and witnessed-completion primitives live in `src-rune/src/effects.rs`. Row mapping, looking-for-peers linger and completion history live in `src-rune/src/row.rs`. The library list uses those primitives in the same production row composition as real Downloads. Soft Edge and Inset Panel keep a trailing horizontal bar. Quiet Line and rows narrower than 520 points use a trailing progress ring. Table rows keep the truthful status text.

## State mapping

Horizontal indeterminate sheen moves left to right in 2.6s. Determinate sheen moves right to left toward the fill in 6s and stays on the empty track. The fill never shimmers. Resume pulses the fill over 2.4s. Looking for peers breathes over 3.2s after a 3s stall. Upload and seeding text shimmer rises over 4s. Getting file info, Checking files and Processing keep their quiet text or still full bar.

Status layers crossfade in place: 200ms enter, 150ms exit, with blur and a check-mark scale when motion is allowed. Only a witnessed transition from a working state into Finished, Seeding or Not seeding celebrates completion: 300ms fill settle, then a check held for 2700ms. Items that are already complete when first seen, including restored Finished rows, do not replay that check.

Effective reduced motion is the app toggle or the OS request. An off app toggle does not override the OS. Reduced motion removes sheen, shimmer, pulses, blur and spatial scale, and keeps 150ms opacity state changes. Look changes keep Download state, focus and completion history.

Look, Cards/Minimal and Reduce motion persist in `settings.json` through [#113](https://github.com/slovakian/opul/issues/113). Effective reduced motion remains the app preference or the OS request. The details sheet uses the same owned progress bar, stretched to the sheet width.

## Verification

```sh
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=2 \
  cargo test --locked -p opul-rune
python3 Scripts/check-rune-effects.py
```

The production Rune runtime tests dispatch pointer input against the real core and isolated temporary libraries. They cover live pause, resume, finish and fail; restored Finished rows that stay idle; look changes that keep pause state and completion history; app and OS reduced motion; and looking-for-peers linger.

`OPUL_RUNE_EFFECT_FIXTURES=1` overlays controlled-clock presentation rows for torrent, seeding, checking, magnet, stalled, processing and queued states. Those fixtures never write the library. The capture recipe uses isolated `OPUL_RUNE_DATA_DIR` and `OPUL_RUNE_DOWNLOAD_DIR`, records timed trees at 0.6s, 1.2s and 2.0s in light and dark, and asserts sheen direction, unchanged fill geometry, rising seeding masks, settled reduced motion, Quiet Line rings, and looking-for-peers after the linger.

Linux headless Rune tests and GPU `--snap` captures are the coverage for this ticket. Native macOS packaging, accessibility automation, VoiceOver, physical Intel and macOS 13 remain #118.

## Validation record

Verified on Linux x86_64 with rustc 1.99.0. `vp install`, `vp check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy passed. Core tests passed 207. Rune tests passed 42, including the seven effect journeys and the existing navigation, recovery, library, Workspace and direct-file journeys. `python3 Scripts/check-rune-effects.py` recorded the timed captures.

Timed captures: [light 0.6s](evidence/effects/soft-light-0.6.png), [light 1.2s](evidence/effects/soft-light-1.2.png), [light 2.0s](evidence/effects/soft-light-2.0.png), [dark 1.2s](evidence/effects/soft-dark-1.2.png), [reduced motion](evidence/effects/reduced-light.png), [Quiet Line](evidence/effects/quiet-light.png), [looking for peers](evidence/effects/looking-light.png), [narrow Soft Edge](evidence/effects/narrow-light.png), and [motion samples](evidence/effects/motion-summary.json).

The Tauri desktop crate did not build on this Linux host. macOS bundle runs, VoiceOver, physical Intel and macOS 13 remain unverified here.
