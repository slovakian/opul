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

Linux headless checks are the coverage for this ticket on this host. A signed two-process demonstration between packaged macOS Rune bundles still needs a Mac. #118 retains that packaged run, release signing, notarization, physical Intel and macOS 13.

## Validation record

Verified on Linux x86_64 with rustc 1.99.0 after rebasing onto #112 at `f2ab7e2`. `vp install`, `vp check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy (`-D warnings`) passed. Core tests passed 207. Rune tests passed 95, including the updater state-model tests, the five update journeys, and the earlier Settings, torrent, torrent-details, details-sheet, effects, appearance, navigation, recovery, library, Workspace and direct-file journeys.

This host has no GPU adapter, so a live two-process relaunch of packaged Rune bundles was not run. Headless Runtime tests cover state, persistence, signature rejection, throwaway-bundle replacement, delayed Restart confirmation and core Stopped. The signed two-bundle macOS demonstration remains open for a Mac host and #118.
