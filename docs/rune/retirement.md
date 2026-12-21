# Tauri and React retirement

Issue [#119](https://github.com/slovakian/opul/issues/119) retires the replaced Tauri and React frontend after [#118](https://github.com/slovakian/opul/issues/118) recorded replacement evidence.

Rune is the sole shipped Opul application. The Rust core, engine seams, feature tracker, FFmpeg/Python tooling, product ADRs, and migration evidence stay. Framework-specific Tauri and patch-transport requirements are superseded by [ADR 0028](../adr/0028-rune-interface.md).

## Removed

- `src-tauri/` commands, channels, updater adapter, and packaging
- `frontend/` React interface, unit tests, and assets that now live under `assets/` or `src-rune/resources/emoji/`
- Playwright UI and bench suites
- Tauri package, DMG, smoke, and updater-manifest scripts
- Tauri packaged video-journey drivers

## Retained

- `opul_core` and its tests, including optional legacy library import that leaves previous files intact
- Production Rune app, owned kit, and headless journeys
- Disposable prototypes in `prototypes/`
- Feature inventory, FFmpeg fetch/verify, Python runtime, and compatibility tools
- Durable records under `docs/rune/` and `docs/evidence/`

## Data

Rune keeps its own Application Support folders (`Opul Rune` / `Opul Rune Nightly`). Development and smoke tests use `OPUL_RUNE_DATA_DIR` and `OPUL_RUNE_DOWNLOAD_DIR`. Previous Tauri libraries are not opened, imported, or deleted by this retirement.

## Supported checks

```sh
vp check
vp run features:check
cargo fmt --all --check
cargo clippy --locked -p opul-rune --all-targets -- -D warnings
cargo test --workspace
cargo test --locked -p opul-rune -- --test-threads=1
Scripts/test-rune-packaging.sh
Scripts/package-rune.sh debug
Scripts/smoke-rune.sh
python3 Scripts/check-rune-app.py --skip-build
```

Local and CI packages stay ad-hoc signed. The Rune update public key stays the development placeholder.
