# Contributing to Opul

Focused pull requests and bug reports are welcome. Discuss large changes in an issue before starting, unless the maintainer has already requested the work.

The supported application is the Rune shell in `src-rune`. See the [recorded behavior baseline](docs/rune/baseline.md), [parity gate](docs/rune/parity.md), and [retirement record](docs/rune/retirement.md). Disposable prototypes stay in `prototypes/` and are not production components.

The [native visual study](docs/rune/visual-treatment.md) records the chosen Soft Edge default, user-selectable looks and required reduced-motion setting. Run `Scripts/rune-visual.sh`; its fixtures stay in memory.

Rune packaging, launch, and verification:

```bash
Scripts/package-rune.sh debug
Scripts/launch-rune.sh
Scripts/smoke-rune.sh
python3 Scripts/check-rune-app.py
Scripts/package-rune.sh release stable arm64
Scripts/package-rune-dmg.sh release stable arm64
python3 Scripts/check-rune-parity.py
python3 Scripts/check-rune-performance.py
python3 Scripts/check-rune-media.py
python3 Scripts/check-rune-updates.py
python3 Scripts/check-rune-effects.py --binary ".build/rune/Opul Rune.app/Contents/MacOS/opul-rune"
```

`Scripts/launch-rune.sh` always uses isolated filler directories unless `OPUL_RUNE_DATA_DIR` and `OPUL_RUNE_DOWNLOAD_DIR` are set. Never point those variables at a real Opul or Opul Nightly library. Release signing uses `APPLE_SIGNING_IDENTITY`. Notarization uses `NOTARY_APPLE_ID`, `NOTARY_TEAM_ID`, and `NOTARY_PASSWORD`. Signed Rune updates use `RUNE_SIGNING_PRIVATE_KEY` and `OPUL_RUNE_UPDATE_PUBKEY`. Do not invent those secrets. Local and CI packages stay ad-hoc signed. The packaged update public key stays the development placeholder until a production key is configured.

The [Rune navigation journey](docs/rune/navigation.md) covers real library filtering, independent Workspace disclosure, persistent expansion and narrow navigation. `python3 Scripts/check-rune-navigation.py` checks the signed bundle through native input, preference write failure/Retry and four fresh processes.

The [Rune Download effects](docs/rune/effects.md) cover progress, shimmer, status crossfades, witnessed completion and reduced motion. `python3 Scripts/check-rune-effects.py` records timed headless captures with isolated data directories.

Install Node dependencies with `vp install --frozen-lockfile` when you need the feature tracker or remaining JavaScript checks, then run:

```bash
vp check
Scripts/test.sh
Scripts/package-rune.sh debug
Scripts/smoke-rune.sh
```

Keep persisted download state in Rust. FFmpeg and ffprobe are fetched by checksum from the pinned tools release before native builds. Contributors do not install them separately. Optional video tools are downloaded from Setup or Settings ▸ Tools after consent; settings apply immediately. Use a build version of at least `0.2.2` for runtime 1, for example `MARKETING_VERSION=0.2.2 Scripts/package-rune.sh debug stable arm64`. The default development version is older and will correctly reject that runtime.

`OPUL_RUNE_DATA_DIR` and `OPUL_RUNE_DOWNLOAD_DIR` isolate local testing from any library. Use distinct data directories for stable and Nightly. The hidden `OPUL_YT_DLP=/absolute/path/to/yt-dlp` override is for testing the media engine; it bypasses managed selection and cannot verify Setup, signatures, updates, or recovery. It is not a supported app setting.

Read [the glossary](GLOSSARY.md), [tools architecture](docs/adr/0026-managed-video-tools.md), [module contract](docs/video-tools.md), [Rune interface](docs/adr/0028-rune-interface.md), and [release checks](docs/releasing.md) before changing tools. Test the public core interface, Rune journeys, or packaged bundle. Use generated CC0 fixtures or attributed public-domain/Creative Commons media. App-owned text says “video sites” and “video pages”; preserve upstream yt-dlp errors verbatim.

Run `vp check`, `vp run features:check`, `cargo fmt --all --check`, `cargo clippy --locked -p opul-rune --all-targets -- -D warnings`, `cargo test --workspace`, and `cargo test --locked -p opul-rune -- --test-threads=1`. `Scripts/test.sh` combines formatting, workspace tests, and Rune journeys. Packaging and network smoke tests are separate; record which app, architecture, macOS version, and commit each result covers.

Describe the user-visible behavior, tradeoffs, and verification in your PR. Contributions are licensed under the MIT License.
