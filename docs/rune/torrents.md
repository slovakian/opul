# Rune torrent intake and controls

Issue [#111](https://github.com/slovakian/opul/issues/111) adds magnets, remote `.torrent` links, explicit Torrent choice, and the native `.torrent` picker to the production Rune shell. It builds on the [direct-file shell](direct-download.md), [Workspace destinations](workspaces.md), [library composition](library.md), [Download effects](effects.md) and the [details sheet](details-sheet.md). Soft Edge remains the default look.

Classification matches the current frontend baseline. A `magnet:` link or an HTTP(S) URL whose path ends in `.torrent` submits as a torrent. Known file suffixes stay direct files. Any other link opens **Choose download type** with File, Video or playlist, and Torrent. Cancel keeps the draft. **Download options** can force Automatic, File, Video or playlist, or Torrent, and **Open .torrent** uses the native picker. The picker accepts one `.torrent` file of at most 16 MB. This slice does not register OS protocol or file associations.

Torrent intake uses the displayed Workspace or Saved Folder destination from #105, including temporary choices and aggregate **Choose…** confirmation. The core still rejects a duplicate active info hash. Video format and playlist handling remain [#115](https://github.com/slovakian/opul/issues/115).

Rows show **Getting file info…** while a magnet is resolving, then truthful progress and rates. Pause, Resume, Cancel, Retry and Remove from list follow core capabilities. Remove from list keeps files. A complete torrent uses **Start seeding** and **Stop seeding** instead of Pause. Restart reattaches with Checking files when the core asks for it, and a deliberate pause or stopped-seeding hold survives relaunch.

The #110 details sheet stays in place. Torrent files, trackers, ratio, and sheet Start/Stop seeding are recorded in [torrent details](torrent-details.md).

## Verification

```sh
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=2 \
  cargo test --locked -p opul-rune -- --test-threads=1
```

The Rune journeys use temporary data and download directories, a loopback tracker and peer, and the real core. They cover:

- baseline classification for magnets, `.torrent` URLs, file suffixes and ambiguous links
- magnet download from a local peer, output bytes, Start/Stop seeding, restart holds, and Remove from list keeping files
- native picker cancellation, picker intake into the displayed Saved Folder, and a remote `.torrent` URL
- ambiguity cancel, explicit Torrent choice, and duplicate rejection
- pause, person-hold persistence, resume, and completion
- oversized or non-torrent picker rejection
- aggregate Choose… confirmation
- Quit stopping in-progress torrent peer traffic
- the existing details sheet still opening on a torrent, now with ratio, files and trackers

Linux headless Rune checks are the coverage for this ticket. Native macOS file dialogs, last-window close on a packaged app, VoiceOver, physical Intel and macOS 13 remain #118. Headless Quit and last-window close share the same `backend.finish()` shutdown barrier.

## Validation record

Verified on Linux x86_64 with rustc 1.99.0 after rebasing onto #110 at `1470c77`. `vp install`, `vp check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy (`-D warnings`) passed. Core tests passed 207. Rune tests passed 55, including the eight torrent journeys, the five details-sheet journeys, and the earlier navigation, recovery, library, Workspace, effects and direct-file journeys.

This host cannot establish native macOS file dialogs, last-window close on a packaged `.app`, VoiceOver, physical Intel or macOS 13. Those remain #118. Headless coverage does establish picker cancellation through Rune's fixture dialog, isolated torrent output, persistence, and Quit stopping torrent work.
