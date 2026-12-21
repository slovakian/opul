# Packaged video-tools acceptance

Run this against a copied Rune app, with production tool sources and an isolated library. The [Rune media journey](rune/media.md) and `python3 Scripts/check-rune-media.py` exercise Setup, waiting identity, built-in FFmpeg, and quit. Headless Rune tests cover the same tools states without a window.

Every packaged journey uses a throwaway `.app` copy and isolated `OPUL_RUNE_DATA_DIR` / `OPUL_RUNE_DOWNLOAD_DIR` with filler data. Do not point those variables at a real Opul or Opul Nightly library.

```sh
Scripts/package-rune.sh debug
python3 Scripts/check-rune-media.py --skip-build
```

The journey records versions, output checks, and a Stopped checkpoint after quit. Distinguish fixture evidence from a real packaged run. See [Rune parity](rune/parity.md) for the packaged acceptance record.
