# Rune optional video tools

Issue [#114](https://github.com/slovakian/opul/issues/114) fills the Settings Tools section left by [#113](settings.md) and builds on the production [direct-file shell](direct-download.md), [torrent intake](torrents.md), [torrent details](torrent-details.md), [Workspace destinations](workspaces.md), [Workspace appearances](appearance.md) and [signed updates](updates.md). Issue [#116](https://github.com/slovakian/opul/issues/116) keeps those tools working through updates, failures, removal, and recovery. Soft Edge remains the default look. Installation, verified Python/yt-dlp pairing, health checks, updates and process-group shutdown stay in the existing `opul_core::video_tools` module.

Direct files and torrents need no video tools. Opening or dismissing Setup never starts a download. First-launch Setup is recorded in `video-tools-setup.json`, outside `settings.json`. Tools choices live in `Tools/state.json`. `settings.json` stays independent of navigation, library and destination preference files. Nightly Rune keeps a separate Application Support folder (`Opul Rune Nightly`) so Stable and Nightly Tools state cannot mix.

## States and entry points

Settings ▸ Tools renders exactly one of **Not set up**, **Turned off**, **Setting up**, **Ready** and **Not working**. Tools controls commit immediately and use **Done**, not the Settings draft. Built-in FFmpeg and ffprobe versions are shown when the core can read them from `Contents/Resources/media-tools`. Locating those packaged tools is recorded in [media](media.md).

The first launch offers Setup unless tools are already Ready or Turned off. **Not now** dismisses the offer. **Don't show this again** turns tools off. **Help ▸ Set Up Video Tools…**, Settings ▸ Tools ▸ **Set Up Video Tools…**, and the sidebar Setting up line reopen the same view without installing. Consent on a Not set up video submission saves the waiting Download, then starts setup. **Not now** drops that pending submission. Turned off disables Video in the type controls with the Settings explanation.

A supported media-page Download added before Ready keeps its identity, format, Workspace and Saved Folder while it waits, then starts when a verified pair becomes Ready. Waiting rows expose Set up or Try again from the core capabilities.

## Updates, diagnostics, and removal

Ready shows installed versions, the last successful check, and one update substatus: up to date, available, updating with progress, failed, or waiting for a newer runtime. **Check for updates** and **Update** use the immediate tools bridge. **Keep up to date** stays the automatic-install choice. Nightly yt-dlp appears only when this build is Nightly. A candidate pair becomes the selected pair only after signature, checksum, and health checks. A failed update keeps Ready and the last usable pair.

Not working shows **Details**, **Copy details**, and **Try again**. Copy details writes the core diagnostics. Failed video Downloads keep their original error and, when an update is available and automatic install is off, show **An update may fix this** with **Update**.

**Remove…** asks for confirmation. Cancel leaves the selected pair. Confirm stops relying video work, keeps partial and finished files, and leaves Download identity, destination, and format. Affected media waits until explicit setup. **Don't offer video tools again** persists Turned off. Direct files and torrents stay usable. Quit during an update stops owned work and never leaves a mixed pair.

## Verification

```sh
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=2 \
  cargo test --locked -p opul-rune -- --test-threads=1
```

The Rune journeys use isolated temporary libraries, loopback HTTP, signed local video-tools fixtures with generated Ed25519/OpenPGP keys, and a local torrent swarm. They cover:

- first-launch Setup that never downloads, Not now persistence, Don't show this again, and a fresh process
- the five exclusive Settings Tools states, keep-up-to-date persistence, and direct-file plus torrent intake in each state
- consent Not now, consented waiting, cancel, retry, identity retention, and resume after Ready
- Help/Settings Setup re-entry without installing
- Quit during setup, Not working after a broken `Tools/state.json`, and Turned off Video explanation
- `settings.json` remaining free of tools choices
- manual check, failed update that keeps Ready, successful update, keep-up-to-date persistence, and a fresh process
- removal confirmation and cancel, finished-file retention, waiting identity/destination/format, resume after explicit setup, and direct-file plus torrent intake after removal
- recovery after a missing interpreter, Copy details, Try again, and a fresh process
- Quit during an update without a mixed pair
- Nightly yt-dlp isolated from Stable Tools state
- failed media update advice with automatic install off
- removal with Don't offer video tools again across a fresh process

Linux headless Rune checks are the coverage for these tickets. The fixture interpreter can probe a waiting page after Ready. Completing a media file uses host FFmpeg/ffprobe copied into a throwaway Resources directory, as recorded in [media](media.md). This host cannot install the real macOS Python runtime, click native Help menus, run VoiceOver, or exercise a packaged `.app`. Those remain #118.

## Validation record

#114 was verified on Linux x86_64 with rustc 1.99.0 after rebasing onto #117 at `bc1edfe`. `vp install --frozen-lockfile`, `vp run check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy (`-D warnings`) passed. Core tests passed 207. Rune tests passed 101, including the six video-tools journeys and the existing appearance, navigation, recovery, library, Workspace, effects, details, torrent, Settings, updates and direct-file journeys.

#116 was verified on Linux x86_64 with rustc 1.99.0 on `integration/99-rune-redesign` at `54534b9`. The same package checks passed: `vp install --frozen-lockfile`, `vp run check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy (`-D warnings`). Core tests passed 207. Rune tests passed 120, including the seven maintenance journeys and the existing media, appearance, navigation, recovery, library, Workspace, effects, details, torrent, Settings, updates, video-tools and direct-file journeys.

The Vite+ built-in `vp check` currently reports two pre-existing `unicorn(no-unreadable-array-destructuring)` findings in `frontend/lib/color-suggestions.ts` from #106. The same findings reproduce on the integration head without this ticket. `vp run check` is the package script and passed.

This host cannot establish native macOS Help-menu clicks, the signed macOS runtime install, VoiceOver, a packaged `.app` tools journey, physical Intel or macOS 13. Headless coverage does establish consent, the five states, waiting/resume identity, isolated fixture setup, update/removal/recovery, torrent and file intake, persistence, and Quit stopping the session. #118 retains the packaged tools-journey gate.
