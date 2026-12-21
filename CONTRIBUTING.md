# Contributing to Opul

Focused pull requests and bug reports are welcome. Discuss large changes in an issue before starting, unless the maintainer has already requested the work.

For the Rune migration, see the [recorded behavior baseline](docs/rune/baseline.md) and [isolated native preview](docs/rune/preview.md). `Scripts/rune-preview.sh` builds and opens the disposable preview independently of the production app.

The [native visual study](docs/rune/visual-treatment.md) records the chosen Soft Edge default, user-selectable looks and required reduced-motion setting. Run `Scripts/rune-visual.sh`; its fixtures stay in memory. Production preferences and owned components are separate migration work.

The [production Rune direct-file journey](docs/rune/direct-download.md) uses the real Rust core. `Scripts/package-rune.sh` builds its macOS bundle; `python3 Scripts/check-rune-app.py` checks native folder selection, downloads, Quit, and restoration in a fresh process. Its library uses `OPUL_RUNE_DATA_DIR` and `OPUL_RUNE_DOWNLOAD_DIR`, separate from the existing shell and disposable previews.

Rune packaging, launch, and the final parity gate:

```bash
Scripts/package-rune.sh debug
Scripts/launch-rune.sh
Scripts/smoke-rune.sh
Scripts/package-rune.sh release stable arm64
Scripts/package-rune-dmg.sh release stable arm64
python3 Scripts/check-rune-parity.py
python3 Scripts/check-rune-performance.py
python3 Scripts/check-rune-media.py
python3 Scripts/check-rune-updates.py
python3 Scripts/check-rune-effects.py --binary ".build/rune/Opul Rune.app/Contents/MacOS/opul-rune"
```

`Scripts/launch-rune.sh` always uses isolated filler directories unless `OPUL_RUNE_DATA_DIR` and `OPUL_RUNE_DOWNLOAD_DIR` are set. Release signing uses `APPLE_SIGNING_IDENTITY`. Notarization uses `NOTARY_APPLE_ID`, `NOTARY_TEAM_ID`, and `NOTARY_PASSWORD`. Signed Rune updates use `RUNE_SIGNING_PRIVATE_KEY` and `OPUL_RUNE_UPDATE_PUBKEY`. Do not invent those secrets. The Tauri/React frontend remains until #119. See [Rune parity](docs/rune/parity.md).

The [Rune navigation journey](docs/rune/navigation.md) covers real library filtering, independent Workspace disclosure, persistent expansion and narrow navigation. `python3 Scripts/check-rune-navigation.py` checks the signed bundle through native input, preference write failure/Retry and four fresh processes.

The [Rune Download effects](docs/rune/effects.md) cover progress, shimmer, status crossfades, witnessed completion and reduced motion. `python3 Scripts/check-rune-effects.py` records timed headless captures with isolated data directories.

Install dependencies with `vp install --frozen-lockfile`, then run:

```bash
pnpm exec playwright install webkit
Scripts/test.sh
Scripts/package_app.sh debug
Scripts/smoke_test.sh
```

The UI uses the official shadcn skill installed in `.agents/skills/shadcn`. Use Base UI primitives, semantic colors, Sidebar popover menus, and the existing Rust commands. Keep persisted download state in Rust.

FFmpeg and ffprobe are fetched by checksum from the pinned tools release before native builds. Contributors do not install them separately. Optional video tools are downloaded from Setup or Settings ▸ Tools after consent; settings apply immediately. Use a build version of at least `0.2.2` for runtime 1, for example `MARKETING_VERSION=0.2.2 Scripts/package_app.sh debug stable arm64`. The default development version is older and will correctly reject that runtime.

`OPUL_DATA_DIR` and `OPUL_DOWNLOAD_DIR` isolate local testing from your library. Use distinct data directories for stable and Nightly. The hidden `OPUL_YT_DLP=/absolute/path/to/yt-dlp` override is for testing the media engine; it bypasses managed selection and cannot verify Setup, signatures, updates, or recovery. It is not a supported app setting.

Read [the glossary](GLOSSARY.md), [tools architecture](docs/adr/0026-managed-video-tools.md), [module contract](docs/video-tools.md), and [release checks](docs/releasing.md) before changing tools. Test the public commands/snapshots, reducer, or existing mocked desktop bridge. Use generated CC0 fixtures or attributed public-domain/Creative Commons media. App-owned text says “video sites” and “video pages”; preserve upstream yt-dlp errors verbatim.

Run `vp check`, `vp test`, `vp exec tsc --noEmit`, `cargo test --workspace`, and `vp run test` (the package's Playwright script). `Scripts/test.sh` combines Rust tests, unit tests, frontend build, and Playwright. Packaging and network smoke tests are separate; record which app, architecture, macOS version, and commit each result covers.

Describe the user-visible behavior, tradeoffs, and verification in your PR. Contributions are licensed under the MIT License.
