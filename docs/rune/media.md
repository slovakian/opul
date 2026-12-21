# Rune media, playlists, and built-in FFmpeg

Issue [#115](https://github.com/slovakian/opul/issues/115) saves supported media pages, audio, and playlists through the Rune interface. It reuses the [#114](tools.md) waiting/setup/Ready path, the displayed Workspace destination from [#105](workspaces.md), and the existing media engine. Soft Edge remains the default look.

Download options keep Automatic, File, Video or playlist, and Torrent. Ambiguous links still ask File / Video or playlist / Torrent. Video format presets are Workspace default, Best available, Best MP4, 1080p, 720p, Original file, MP3 audio, and M4A audio. A format choice lasts until navigation changes. **Set as workspace default** writes the existing core format command. Direct files still submit as Original. Subtitles, thumbnails, custom formats, and sign-in stay unexposed.

A playlist stays one waiting row until video tools can probe. Probe then expands ordered individual Downloads, keeps the first unique identity, and skips URLs already in that Workspace. Rows keep core stages, progress, and pause/resume/cancel/retry/removal.

The media engine still reads FFmpeg and ffprobe only from `resources/media-tools`. `Scripts/package-rune.sh` fetches the architecture-matched macOS pair and copies it into `Contents/Resources/media-tools`. Missing or unreadable tools fail media post-processing with the reinstall message. Direct files and torrents stay usable.

## Verification

```sh
CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_BUILD_JOBS=2 \
  cargo test --locked -p opul-rune -- --test-threads=1
```

The Rune journeys use isolated temporary libraries, loopback media fixtures, signed local video-tools fixtures, and host FFmpeg/ffprobe copied into a throwaway Resources directory. Media journeys that complete or fail post-processing re-exec with every PATH directory that contains `ffmpeg` or `ffprobe` removed, so the engine can use only the staged Resources pair. They cover format presets, Workspace defaults, ambiguity cancel, merge, MP3/M4A extraction, playlist expansion and per-Workspace deduplication, waiting playlist identity, missing-tool failure, pause across quit and a fresh process, and owned process cleanup.

Linux headless Rune checks are the coverage on this host. The published built-in tools are macOS binaries, so this run cannot execute architecture-matched packaged FFmpeg/ffprobe or a packaged `.app`. Those remain open for #115/#118.

## Validation record

Verified on Linux x86_64 with rustc 1.99.0 on `integration/99-rune-redesign` at `b9a158a`. `vp run check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy (`-D warnings`) passed. Core tests passed 207. Rune tests passed 113, including the five media journeys and the existing appearance, navigation, recovery, library, Workspace, effects, details, torrent, Settings, updates, video-tools and direct-file journeys.

The Vite+ built-in `vp check` currently reports two pre-existing `unicorn(no-unreadable-array-destructuring)` findings in `frontend/lib/color-suggestions.ts` from #106. The same findings reproduce on the integration head without this ticket. `vp run check` is the package script and passed.

This host cannot fetch or execute the published macOS FFmpeg/ffprobe pair, package a `.app`, or run native macOS menus. Headless coverage does establish format presets, Workspace defaults, playlist expansion, waiting identity, PATH-isolated merge and audio output from Resources tools, missing-tool failure, direct-file and torrent intake, pause across quit and a fresh process, and owned process cleanup.
