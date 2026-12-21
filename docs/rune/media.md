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

Headless Rune journeys copy host FFmpeg/ffprobe into a throwaway Resources directory. Packaged verification uses `Scripts/package-rune.sh` and the architecture-matched pair in `Contents/Resources/media-tools`.

## Validation record

Verified on Linux x86_64 with rustc 1.99.0 on `integration/99-rune-redesign` at `b9a158a`. `vp run check`, `vp test` (107 tests), `vp run build`, `vp run features:check`, `cargo fmt --all --check` and strict Rune Clippy (`-D warnings`) passed. Core tests passed 207. Rune tests passed 113, including the five media journeys and the existing appearance, navigation, recovery, library, Workspace, effects, details, torrent, Settings, updates, video-tools and direct-file journeys.

The Vite+ built-in `vp check` currently reports two pre-existing `unicorn(no-unreadable-array-destructuring)` findings in `frontend/lib/color-suggestions.ts` from #106. The same findings reproduce on the integration head without this ticket. `vp run check` is the package script and passed.

This host cannot fetch or execute the published macOS FFmpeg/ffprobe pair, package a `.app`, or run native macOS menus. Headless coverage does establish format presets, Workspace defaults, playlist expansion, waiting identity, PATH-isolated merge and audio output from Resources tools, missing-tool failure, direct-file and torrent intake, pause across quit and a fresh process, and owned process cleanup.

## Packaged macOS verification

Verified on macOS 26.6.2 arm64 from `integration/99-rune-redesign` at `b726b96bd86ae7600f3995001feececf3fb60766`. `Scripts/package-rune.sh` produced an ad-hoc signed throwaway `Opul Rune.app`. The published arm64 FFmpeg/ffprobe 9.0.2 pair was copied into `Contents/Resources/media-tools` (ffmpeg SHA-256 `d6e03dcea849a90b95da07d27f602f87a817d82d988a2581a64664539b8074f5`, ffprobe SHA-256 `10dbf827fe9dad25b48d2f6050d0acfc1b92a61ba54d8124cc2286578b59e579`, minos 13.0, system dylibs only).

The packaged binary ran with `PATH=/usr/bin:/bin:/usr/sbin:/sbin`, so developer Homebrew and `/usr/bin` FFmpeg/ffprobe were unavailable. Isolated `OPUL_RUNE_DATA_DIR` and `OPUL_RUNE_DOWNLOAD_DIR` kept the journey off any real Opul library. Settings ▸ Tools showed `FFmpeg 9.0.2 · ffprobe 9.0.2`. The app log resolved Resources from the throwaway bundle. yt-dlp received `--ffmpeg-location` pointing at that bundle's `media-tools`.

Representative packaged outputs, probed with the bundled ffprobe:

- Best MP4 of a loopback MKV page finished as `Convert clip (1).mkv` with h264+aac. Best MP4 remuxes when yt-dlp merges separate streams; a single MKV keeps its container.
- Best available of a DASH page merged separate h264 and aac streams into `Merge clip (1).mp4`.
- MP3 audio of a WAV page extracted `MP3 clip (1).mp3`.
- M4A audio of a WAV page extracted `M4A clip (1).m4a`.

Quit recorded core Stopped. Homebrew FFmpeg 9.1 was used only to generate the loopback fixtures. VoiceOver, physical Intel, and macOS 13 remain #118.
