# Rune torrent details sheet

Issue [#112](https://github.com/slovakian/opul/issues/112) adds torrent files, trackers, live swarm figures, the ratio-limit field, and sheet Start/Stop seeding to the production [details sheet](details-sheet.md). It builds on [torrent intake and row controls](torrents.md). Soft Edge remains the default look.

Opening a torrent shows uploaded bytes, upload and download rates, share ratio, and peers/seeds. File names and sizes appear when metadata is present. A single file is listed directly; multiple files stay collapsed until opened. Trackers are listed the same way and open through Rune's URL request. The sheet does not add file-selection or priority controls. Stored priorities remain in the projection.

**Stop seeding at ratio** matches the baseline inspector: empty keeps seeding, Save writes a positive finite limit, and invalid input stays in the sheet. Start seeding after a reached limit clears that limit. Starting again after a manual stop keeps it. Complete torrents use Start seeding and Stop seeding in the sheet and its actions popover.

Unavailable metadata shows quiet placeholders. Live projections update the open sheet. Removing the selected torrent closes it and ignores stale ratio or tracker actions. Nested Download actions still dismiss before the sheet.

## Verification

```sh
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=2 \
  cargo test --locked -p opul-rune -- --test-threads=1
```

The Rune journeys use temporary data and download directories, injected torrent fixtures, a loopback tracker and peer, and the real core. They cover:

- fixture peers/seeds, rates, uploaded bytes, ratio, multi-file names/sizes, and tracker opening
- unresolved metadata placeholders
- invalid ratio input, command failure, nested Escape, removal, and stale actions
- a real isolated torrent with files, trackers, persisted ratio, Start/Stop seeding, and clearing a reached limit

Linux headless Rune checks are the coverage for this ticket. Native macOS tracker opening, VoiceOver, physical Intel and macOS 13 remain [#118](https://github.com/slovakian/opul/issues/118).

## Validation record

Verified on Linux x86_64 with rustc 1.99.0 after rebasing onto #106 at `bb8c028`. `vp install`, `vp check`, `vp exec tsc --noEmit`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy (`-D warnings`) passed. Core tests passed 207. Rune tests passed 77, including the four torrent-details journeys, the earlier torrent intake journeys, the five details-sheet journeys, and the navigation, recovery, library, Workspace, effects, Settings, appearance and direct-file journeys.

This host cannot establish native macOS tracker opening, VoiceOver, physical Intel or macOS 13. Those remain #118. Headless coverage does establish semantic sheet interaction, isolated torrent output, persisted ratio and seeding intent, and clearing a reached ratio limit.
