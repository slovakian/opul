# Rune parity and release gate

Issue [#118](https://github.com/slovakian/opul/issues/118) is the packaged acceptance gate for the Rune redesign. Soft Edge remains the default look. [#119](https://github.com/slovakian/opul/issues/119) retired the Tauri/React frontend after this gate passed.

Every packaged journey uses a throwaway `.app` copy and isolated `OPUL_RUNE_DATA_DIR` / `OPUL_RUNE_DOWNLOAD_DIR` with filler data. Do not point those variables at a real Opul or Opul Nightly library, and do not open a real installed Opul app.

## Commands

```sh
Scripts/package-rune.sh debug
Scripts/launch-rune.sh
Scripts/smoke-rune.sh
Scripts/package-rune.sh release stable arm64
Scripts/package-rune.sh release stable x64
Scripts/package-rune-dmg.sh release stable arm64
python3 Scripts/check-rune-app.py --skip-build
python3 Scripts/check-rune-navigation.py --skip-build
python3 Scripts/check-rune-parity.py --skip-build
python3 Scripts/check-rune-media.py --skip-build
python3 Scripts/check-rune-updates.py --skip-build
python3 Scripts/check-rune-effects.py --skip-build --binary "$PWD/.build/rune/Opul Rune.app/Contents/MacOS/opul-rune" --output .build/rune/effects-evidence-118
python3 Scripts/check-rune-performance.py --skip-build
python3 Scripts/check-rune-performance.py --skip-build --bundle "$PWD/.build/rune/Opul Rune-arm64.app" --evidence .build/rune/performance-evidence-release
Scripts/test-rune-packaging.sh
```

`Scripts/package-rune.sh` writes the debug host bundle to `.build/rune/Opul Rune.app`. Release and cross-architecture packages write beside that default. Ad-hoc signing is the local and CI default. Developer ID signing needs `APPLE_SIGNING_IDENTITY` after importing `DEVELOPER_ID_CERTIFICATE_P12`. Notarization needs `NOTARY_APPLE_ID`, `NOTARY_TEAM_ID`, and `NOTARY_PASSWORD`. Signed Rune updates need `RUNE_SIGNING_PRIVATE_KEY` and a matching `OPUL_RUNE_UPDATE_PUBKEY`. The checked-in `src-rune/resources/rune-update.json` public key is a development placeholder. Do not invent those secrets, and do not reuse the Tauri updater key.

Jason accepted closing #118 without Developer ID signing or notarization. He has no Apple Developer account for about a month. Notarization is deferred. Local and CI packages stay ad-hoc signed. The Rune update public key stays the development placeholder. Do not wait on those secrets, and do not describe ad-hoc packages as notarized.

## Baseline map

| Baseline area | Passed Rune evidence | Retained tests |
| --- | --- | --- |
| Direct HTTP, pause/resume, quit/relaunch, Finder folder | `check-rune-app.py`: two 8,224,768-byte files, Command-Q and last-window close | `opul-rune` direct-file journeys; core transfer tests |
| Clipboard, details, Finder reveal | `check-rune-parity.py` HTTP journey wrote 257,024 bytes, SHA-256 `0d143b311424605f13b3e6f47e54faf1a95ba7e08ea373ef40f946208d276647` | details-sheet journeys |
| Magnets and local torrent swarm | parity torrent journey wrote 1,536 bytes from a loopback seeder | torrent and torrent-details journeys |
| Media pages, Setup, built-in FFmpeg | `check-rune-media.py`: consented Setup, FFmpeg/ffprobe 9.0.2, h264+aac output, tools update check, removal confirmation canceled | media and tools journeys |
| Recovery | parity lock-held startup showed the library error and Retry | recovery journeys |
| Navigation, menus, shortcuts | `check-rune-navigation.py` at 680/1180 points and four fresh processes; parity Command-N, Command-comma, Command-F | navigation journeys |
| Looks and reduced motion | parity persisted Inset Panel and app Reduce motion across a fresh process; live OS Reduce Motion kept the app preference off and showed the system note | settings and effects journeys |
| Design and motion | packaged light/dark, wide/narrow, and reduced-motion captures; timed sheen samples from the packaged binary | effects journeys |
| Signed updates | throwaway 0.1.0/0.2.0 bundles: tampered archive rejected, signed archive replaced the bundle, relaunch showed 0.2.0 | updater journeys |
| Idle libraries | debug and release 20-row and 500-row measurements | `library_feed::tests::seed_benchmark_library` |

Partial baseline features stay at the exposed subset recorded in [baseline](baseline.md). This gate does not add file selection, tracker editing, cookie settings, or other dormant controls.

## Packaged results

Verified on macOS 26.6.2 arm64. Native runs used the ad-hoc signed debug bundle unless noted.

- Soft Edge was the clean-install default. Quiet Line and Inset Panel switched live. A fresh process restored Inset Panel and Reduce motion on.
- App-requested reduced motion removed sheen in the packaged timed captures. A live packaged window with the OS Reduce Motion request and the app preference off showed Settings text that the system currently requests reduced motion, and the fetching bar stayed a still fill. Headless `--snap` does not read the macOS preference; that capture path is not OS evidence.
- HTTP, torrent, and media outputs were rechecked on disk after the journeys. Media used the packaged Resources tools with developer PATH unavailable.
- After an in-place signed replacement, System Events lost assistive access to the still-running process. The journey read `rune-update.json` version 0.2.0 and relaunched. The Restart button was not observed on that run.
- Release arm64 packaging produced `.build/rune/Opul Rune-arm64.app`, minos 13.0, ad-hoc signature, and the published arm64 FFmpeg/ffprobe hashes. `Scripts/smoke-rune.sh` opened a window for both the debug and release bundles.
- `Scripts/package-rune-dmg.sh release stable arm64` wrote `Opul-Rune-arm64.dmg` (26,435,903 bytes, SHA-256 `5e989ae33565714913741c9bba2ffd85280de59a852b0647211eee437bd02ecc`) and verified the mounted app. Notarization was skipped because the notary secrets are unset. The DMG is a local build artifact and is not committed.

## Performance

The seeded libraries are Waiting-for-video-tools media pages, not finished files. Search latency is the time until the last seeded name appears after pasting into Search. Update latency is the time from starting a loopback HTTP submit until the new row shows live progress.

| Bundle | Library | Launch | Search | Update latency | Idle CPU | Idle RSS |
| --- | --- | --- | --- | --- | --- | --- |
| Debug | 20 | 2.770 s | 733.7 ms | 3781.0 ms | 0.16% | 133776 KB |
| Debug | 500 | 9.327 s | 900.5 ms | 3696.1 ms | 0.33% | 226474 KB |
| Release arm64 | 20 | 2.486 s | 812.8 ms | 3747.3 ms | 0.06% | 109656 KB |
| Release arm64 | 500 | 5.303 s | 1003.9 ms | 4029.7 ms | 0.33% | 201554 KB |

The first debug measurement of the 500-row library idled near 41% CPU. The video-tools publisher republished an unchanged snapshot every 250 ms, and `poll` treated that as a visible change, so the whole list rebuilt continuously. The publisher now waits for a real tools change. The large-library idle regression is resolved on this host.

The library list still builds every visible row. There is no virtualized list. Launch and search stay usable at 500 rows on this host.

## Screenshots and timed motion

Design captures from the packaged binary, with effect fixtures and Setup already recorded as shown:

- [wide light](evidence/parity/design-wide-light.png), [wide dark](evidence/parity/design-wide-dark.png)
- [narrow light](evidence/parity/design-narrow-light.png), [narrow dark](evidence/parity/design-narrow-dark.png)
- [app reduced motion](evidence/parity/design-reduced-light.png)
- [live OS reduced motion](evidence/parity/os-reduced-motion.png)

Timed packaged captures: [light 0.6s](evidence/parity/soft-light-0.6.png), [light 1.2s](evidence/parity/soft-light-1.2.png), [light 2.0s](evidence/parity/soft-light-2.0.png), [dark 1.2s](evidence/parity/soft-dark-1.2.png), [reduced motion](evidence/parity/reduced-light.png), [Quiet Line](evidence/parity/quiet-light.png), [looking for peers](evidence/parity/looking-light.png), [narrow Soft Edge](evidence/parity/narrow-light.png), and [motion samples](evidence/parity/motion-summary.json). Determinate sheen moved toward the fill, indeterminate sheen moved left to right, the fill stayed put, and reduced motion removed sheen.

Scripted outcomes: [parity](evidence/parity/result.json), [direct download](evidence/parity/direct-download-result.json), [navigation](evidence/parity/navigation-result.json), [media](evidence/parity/media-result.json), [updates](evidence/parity/updates-result.json), [debug performance](evidence/parity/performance-debug.json), [release performance](evidence/parity/performance-release.json).

## Builds and native runs

| Target | Build | Native run |
| --- | --- | --- |
| macOS 26.6.2 arm64 | Debug and release packages succeeded | Packaged journeys above ran on this host |
| x86_64-apple-darwin | `Scripts/package-rune.sh release stable x64` produced `.build/rune/Opul Rune-x64.app`, thin `x86_64`, ad-hoc signed, minos 13.0. Packaged ffmpeg SHA-256 `a13fcd1cfdf872db80a7d9d5ee59176248525a02857dfd59768cf22863964833`, ffprobe SHA-256 `eb5534fadbdf8f077c40eb81454acf972e83243bf44160a20b74882f52373e98`. | Not run. Launching the x64 binary failed with `Bad CPU type in executable`. This host has no Rosetta and is not physical Intel. |
| macOS 13 | minos 13.0 metadata only | Not run |
| VoiceOver | Not applicable | Not run |

## Signing, notarization, and attribution

This host's only codesigning identity is `Cursor Computer Use Cloud Image`. These secrets are absent locally and from the repository Actions secrets: `DEVELOPER_ID_CERTIFICATE_P12`, `DEVELOPER_ID_CERTIFICATE_PASSWORD`, `NOTARY_APPLE_ID`, `NOTARY_TEAM_ID`, `NOTARY_PASSWORD`, `RUNE_SIGNING_PRIVATE_KEY`, and `OPUL_RUNE_UPDATE_PUBKEY`. Present Actions secrets are `OPUL_RUNTIME_SIGNING_KEY`, `OPUL_WEBSITE_DISPATCH_TOKEN`, `SPARKLE_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY`, and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`. The Tauri key is not a Rune minisign key.

Local and CI packages are ad-hoc signed and not notarized. Notarization is deferred until an Apple Developer account is available. The packaged update public key remains the development placeholder `RWT8iRVV0REtfQVx6fR88brgQ352XvdZFwPAXLDXioHhoBFcM6QbHd1M`. Release and nightly workflows package Rune DMGs, and they publish signed Rune archives only when both Rune signing secrets are set.

`src-rune/Cargo.toml` depends on `rune` at `cca5df6fafb4721d96fe105f126ebfd2ec351bb6` and does not depend on `rune-kit`. Production attribution is in `src-rune/NOTICE.md`. `Scripts/test-rune-packaging.sh` checks that contract.

## Validation record

`vp check` passed 320 files and 185 lint files. `vp test` passed 107 tests. `vp run features:check` reported 70 entries. `Scripts/test-rune-packaging.sh` passed. `cargo fmt --all --check` and strict Rune Clippy (`-D warnings`) passed. Core tests passed 207. The first `cargo test --locked -p opul-rune -- --test-threads=1` run passed 119 and timed out in `aggregate_torrent_intake_asks_for_a_destination`. The snapshot showed `aggregate.bin` Failed with `error starting torrent` after the bytes had arrived. That test passed alone, and the full Rune suite then passed 120. Packaged journeys listed above passed on this Mac.

CI on `cdae13b` failed in `check`, `test-rune`, and `test-rust`. `vp check` rejected the four newly committed parity JSON files until they were formatted. `dtolnay/rust-toolchain@1.99.0` installed that toolchain without rustfmt, so `cargo fmt --all --check` failed before the Rune journeys ran. The six isolated PATH media journeys failed because fixture generation needs a full FFmpeg with lavfi and libx264. The fetched packaged pair has neither, and the GitHub macOS 26 runner image does not ship FFmpeg. Those journeys still remove every PATH directory that contains `ffmpeg` or `ffprobe`. They now resolve the full fixture encoder before that isolation and pass its absolute path to the child. CI installs Homebrew FFmpeg for fixture generation only.

[CI run 50758913356](https://github.com/slovakian/opul/actions/runs/50758913356) on `3b6c874` passed on attempt 2, including `check`, `test-rune`, `test-rust`, both `test-e2e` shards, the Rune and Tauri DMG jobs, and `package-smoke`. Attempt 1 failed only because `test-e2e (1/2)` was cancelled with no runner assigned.

Jason accepted the remaining #118 gate with ad-hoc signing. Notarization is deferred. Local and CI packages stay ad-hoc signed. The Rune update public key stays the development placeholder. VoiceOver, physical Intel, and a macOS 13 run remain unrecorded limitations. #119 retired the Tauri/React frontend; see [retirement](retirement.md).
