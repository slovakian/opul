<p align="center">
  <img src="assets/readme/opul-logo.png" alt="Opul" width="128" height="128" />
</p>

<h1 align="center">Opul</h1>

<p align="center"><strong>A macOS download manager with workspaces for BitTorrent and video/audio page downloads.</strong></p>

<p align="center">
  For Mac users who download torrents and media pages and want them organized, Opul puts BitTorrent and yt-dlp in one workspace-based library—unlike Folx and other torrent-only clients—because workspaces, active/completed views, and mixed source types are first-class.
</p>

<p align="center">
  <img src="assets/readme/opul-hero.png" alt="Opul showing workspaces beside active and completed torrents, video pages, and music tracks" width="100%" />
</p>

## What it is

Opul is a simple Mac app for people who regularly download **both torrents and video/audio pages** and care about keeping them organized—not just queued.

- **Workspaces** group downloads by project or topic (emoji-labeled folders in the sidebar)
- **BitTorrent and page downloads** share one library, with In progress and Completed views
- **Optional video tools** wrap the official [yt-dlp](https://github.com/yt-dlp/yt-dlp) script for video pages and music tracks; torrents and direct links work without that setup
- **Built-in FFmpeg** handles merges and common audio/video post-processing on macOS 13+

The shipping app is the Rune shell in `src-rune`, backed by the Rust application state machine. Stack details matter for contributors; the product story above is what the app is for.

## Install

Download the latest macOS disk images from the [Latest release](https://github.com/slovakian/opul/releases/latest):

- [Opul-Rune-arm64.dmg](https://github.com/slovakian/opul/releases/latest/download/Opul-Rune-arm64.dmg) — Apple Silicon
- [Opul-Rune-x64.dmg](https://github.com/slovakian/opul/releases/latest/download/Opul-Rune-x64.dmg) — Intel

Open the DMG and drag Opul Rune into Applications. Opul can check for updates from Settings ▸ Updates. See [Opul updates](docs/app-updates.md). Local and CI packages are ad-hoc signed until Developer ID signing and notarization are available.

## Develop

Install Xcode Command Line Tools, a stable Rust toolchain, Node.js 24+, and the [Vite+ CLI](https://viteplus.dev/guide/). See [toolchain setup](docs/toolchain.md).

```bash
vp install --frozen-lockfile
Scripts/package-rune.sh
Scripts/launch-rune.sh
```

Optional video tools are configured in Settings ▸ Tools after consent—see [video tools](docs/video-tools.md) and [built-in tools](docs/built-in-tools.md). Licenses and sources: [third-party notices](THIRD_PARTY_NOTICES.md).

Isolated data for development:

```bash
OPUL_RUNE_DATA_DIR=/tmp/opul-rune-dev-state OPUL_RUNE_DOWNLOAD_DIR=/tmp/opul-rune-dev-downloads Scripts/launch-rune.sh
```

Do not point those variables at a real Opul or Opul Nightly library.

## Verify

```bash
Scripts/test.sh
Scripts/package-rune.sh debug
Scripts/smoke-rune.sh
python3 Scripts/check-rune-app.py --skip-build
```

Release app and disk image:

```bash
Scripts/package-rune.sh release stable arm64
Scripts/package-rune-dmg.sh release stable arm64
```

Architecture targets (`arm64` or `x64`) produce `Opul-Rune-arm64.dmg` / `Opul-Rune-x64.dmg`. Packaging notes: [releasing](docs/releasing.md). Interface decision: [ADR 0028](docs/adr/0028-rune-interface.md).

## License

Opul is free and open source under the [MIT License](LICENSE). [Support development](https://github.com/sponsors/slovakian).
