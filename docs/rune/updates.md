# Rune signed updates

Issue [#117](https://github.com/slovakian/opul/issues/117) builds on the production [direct-file shell](direct-download.md) and [Settings shell](settings.md). Soft Edge remains the default look.

Each Rune build reads its own Stable or Nightly feed. Choices live in `app-updates.json` inside `OPUL_RUNE_DATA_DIR`. That file is independent of `settings.json`, `navigation-preferences.json`, `library-preferences.json` and `destination-preferences.json`. Automatic checks default on. Automatic installs default off and take effect only while checks are on. Opul never restarts itself.

## Checking and installing

The first scheduled check runs about a minute after launch, then every 24 hours. Scheduled checks fail silently. Settings ▸ Updates and **Check for Updates…** run a manual check, which reports its error. Checks are single-flight. A missing manifest means Opul is up to date.

Download verifies the minisign signature against the packaged public key, then replaces the `.app` bundle in place. An invalid signature or a failed extract leaves the installed working app untouched. Development builds, translocated copies and read-only disk images can check but not install.

With automatic installs off, a found version claims its notification once across launches. Restart stays user-controlled. Active transfers ask for confirmation. Restart waits for the same core Stopped sequence as Quit, then relaunches.

Isolated work uses `OPUL_RUNE_DATA_DIR`, `OPUL_RUNE_DOWNLOAD_DIR`, `OPUL_RUNE_UPDATE_FEED` and `OPUL_RUNE_UPDATE_PUBKEY`. Never point those at a real library or a real installed app.

## Verification

```sh
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=2 \
  cargo test --locked -p opul-rune
```

Headless Rune journeys and updater state-model tests cover:

- Stable/Nightly channel selection, scheduled and manual checks, single-flight joins, silent scheduled failures and actionable manual errors
- persisted automatic-check/install choices across a fresh process, independent of look and Settings
- notification claims, install restrictions, release-note URLs, and automatic installs that wait for Restart
- minisign rejection, throwaway-bundle replacement, and a bad archive that restores the installed bundle
- Restart confirmation while a transfer is active, Later, and core Stopped after confirm

The packaged macOS demonstration uses throwaway bundles and isolated `OPUL_RUNE_*` directories. #118 retains release signing, notarization, physical Intel and macOS 13.

## Validation record

Verified on Linux x86_64 with rustc 1.99.0 after rebasing onto #112 at `f2ab7e2`. `vp install`, `vp check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy (`-D warnings`) passed. Core tests passed 207. Rune tests passed 95, including the updater state-model tests, the five update journeys, and the earlier Settings, torrent, torrent-details, details-sheet, effects, appearance, navigation, recovery, library, Workspace and direct-file journeys.

The signed two-bundle demonstration ran on macOS 26.6.2 arm64 from `b68c47a` plus the packaged-update fixes that preserve tar execute bits and relaunch through `Tx::relaunch()`. Two throwaway `Opul Rune.app` copies, versions 0.1.0 and 0.2.0, used an isolated feed and isolated data/download directories. The packaged copies included the architecture-matched FFmpeg/ffprobe resources from #115. The run covered:

- fresh-process persistence of automatic-check choices
- a tampered archive that failed minisign verification and left the 0.1.0 bundle executable
- a signed archive that replaced the installed bundle with executable 0.2.0
- delayed Restart: the running process still reported 0.1.0 until the user restarted
- Restart confirmation while a transfer was active, Later, then confirm
- core Stopped with the transfer paused for shutdown, then relaunch into 0.2.0 on the same isolated profile

macOS validation after those fixes: `vp install`, `vp test` (107 tests), `cargo fmt --all --check`, strict Rune Clippy (`-D warnings`), and 109 of 113 Rune tests. The four failing media journeys require host `/usr/bin/ffmpeg` to generate fixtures; that binary is absent on this Mac. The updater tests passed. `vp check` still reports the existing `frontend/lib/color-suggestions.ts` lint. The packaged `rune-update.json` public key remains a development placeholder for #118.
