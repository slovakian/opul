# Releasing Opul

Opul packages the Rune app and [updates itself](app-updates.md) from the signed Rune updater manifests these workflows publish when a release key is configured. Video tools have their own consent and update lifecycle.

## Rune packages

```bash
Scripts/package-rune.sh release stable arm64
Scripts/package-rune.sh release stable x64
Scripts/package-rune-dmg.sh release stable arm64
Scripts/package-rune-dmg.sh release nightly x64
Scripts/launch-rune.sh
Scripts/smoke-rune.sh
```

`Scripts/package-rune.sh` writes a debug host bundle to `.build/rune/Opul Rune.app`. Release and Nightly packages use `Opul Rune` / `Opul Rune Nightly`, architecture-matched FFmpeg, and macOS 13 deployment metadata. Ad-hoc signing is the local and CI default. Developer ID signing uses `APPLE_SIGNING_IDENTITY` after importing `DEVELOPER_ID_CERTIFICATE_P12`. Notarization uses `NOTARY_APPLE_ID`, `NOTARY_TEAM_ID`, and `NOTARY_PASSWORD`. Signed Rune updates need `RUNE_SIGNING_PRIVATE_KEY` and a matching `OPUL_RUNE_UPDATE_PUBKEY`; the checked-in `src-rune/resources/rune-update.json` public key is a development placeholder. `Scripts/sign-rune-update.sh` and `Scripts/generate-rune-updater-manifest.mjs` produce `rune-latest.json` / `rune-nightly.json`. Do not describe ad-hoc packages as notarized, and do not invent signing secrets.

`.github/workflows/ci.yml` builds and smoke-launches the Rune app. `.github/workflows/release.yml` and `nightly.yml` package Rune DMGs only.

## Local packages

Install Xcode command-line tools, Rust, Vite+, and Python 3. Fetch dependencies and validate before packaging:

```bash
vp install --frozen-lockfile
vp check
Scripts/test.sh
Scripts/test-rune-packaging.sh
```

Build each architecture separately. Universal packages are rejected because each installer contains only its matching built-in FFmpeg and ffprobe. Use a version compatible with the signed runtime pointer (runtime 1 requires Opul 0.2.2):

```bash
MARKETING_VERSION=0.2.2 Scripts/package-rune-dmg.sh release stable arm64
MARKETING_VERSION=0.2.2 Scripts/package-rune-dmg.sh release stable x64
```

Install the matching Rust target with `rustup target add aarch64-apple-darwin x86_64-apple-darwin`. Intel is cross-compiled on Apple silicon. Rosetta can execute it locally; record that separately from a physical Intel test. `Scripts/package-rune.sh debug stable arm64` builds just an app. Both scripts accept `nightly`, `--target` triples, and `MARKETING_VERSION`. Git release tags determine release versions; do not bump package manifests to publish.

The outputs are `Opul-Rune-arm64.dmg` and `Opul-Rune-x64.dmg`, or `Opul-Rune-Nightly-arm64.dmg` and `Opul-Rune-Nightly-x64.dmg`. The friendly `Opul-Rune.dmg`/`Opul-Rune-Nightly.dmg` alias refers to the last architecture built. Copy each app to a separate directory before another build replaces the default debug bundle.

Packaging verifies built-in checksums, licenses, signatures and architecture. `tools/verify_rune_package.py` inspects the bundle, verifies the app signature, and emits package evidence. Deployment metadata is evidence of the build target; it does not prove execution on macOS 13.

```bash
python3 tools/verify_rune_package.py ".build/rune/Opul Rune.app" arm64
Scripts/smoke-rune.sh
python3 Scripts/check-rune-app.py --skip-build
python3 Scripts/check-rune-media.py --skip-build
```

The media journey uses a throwaway bundle and isolated `OPUL_RUNE_*` directories. It does not open a real Opul library.

## Tools and source releases

FFmpeg and ffprobe are built in; users install no external programs and configure no tool paths. Normal app builds fetch the matching immutable archive pinned by `tools/ffmpeg/release.env` and verify its checksum. `.github/workflows/ffmpeg.yml` rebuilds only changed source/recipe pins. Every app carries LGPL texts and the exact source/recipe pointer. See [built-in tools](built-in-tools.md) and [third-party notices](../THIRD_PARTY_NOTICES.md).

The optional Python runtime and bare yt-dlp script are downloaded only after consent in Setup or Settings ▸ Tools. Tool changes take effect immediately. The hidden `OPUL_YT_DLP` override exists only for development; it bypasses managed selection and is unsuitable for acceptance testing. See [contributor guidance](../CONTRIBUTING.md).

The [Python runtime workflow](python-runtime.md) produces immutable `python-runtime-<n>` pre-releases and the signed fixed `python-runtime` pointer. Opul signatures are mandatory; Apple Developer ID is optional. Runtime and compatibility-result releases must explicitly remain pre-releases with `--latest=false`, preserving the app updater's `rune-latest.json`. Never overwrite numbered tools assets. Changing recipes or dependencies requires a new numbered release and updated license inventory, followed by signature, relocation, sandbox and permitted-content smoke checks for both architectures.

The [compatibility workflow](video-tools-compatibility.md) checks current stable yt-dlp every three days and nightly weekly. Its cron requires the workflow on the default branch. Work on `integration/58-opul-managed-tools` does not authorize merging it into main or claiming cron has run.

## Acceptance record

For each release candidate, record the exact pushed commit, app version/channel, installer/runtime sizes, SHA-256, signatures, architecture slices, deployment metadata, OS/hardware, and artifact links. Run the full checks against that commit, including `vp check`, feature inventory, Rust workspace tests, Rune journeys, offline tools contracts and packaging/native smoke checks.

Verify fresh consent, Not now/Esc, Turned off and restart; waiting video and playlist identity/destination/format; real permitted-content completion; manual and automatic updates; runtime rollback before its first successful Download; removal with partial output retained and re-setup. Check direct files and torrents throughout. The [packaged media journey](packaged-video-journey.md) and [Rune parity record](rune/parity.md) exercise these paths. Distinguish headless fixture evidence from a real packaged journey. Execute both packages on macOS 13 before closing a final distribution gate; current macOS and Rosetta alone cannot satisfy that requirement.

Audit app-owned copy, release notes and screenshots for “video sites”/“video pages” wording without site brands. Preserve upstream yt-dlp diagnostics. Examples and fixtures must be public domain or Creative Commons with attribution and source links.

## GitHub release

`.github/workflows/release.yml` supports a `v*.*.*` tag or manual dispatch with a patch/minor/major bump. The matrix publishes the two architecture DMGs and the friendly alias. When both Rune signing secrets are set, it generates `rune-latest.json` with `Scripts/generate-rune-updater-manifest.mjs` and verifies public asset checksums. Nightly uses an isolated app identity/data folder and defaults to stable yt-dlp, with an optional nightly script switch.

Optional Developer ID signing uses `DEVELOPER_ID_CERTIFICATE_P12` and `DEVELOPER_ID_CERTIFICATE_PASSWORD`. Notarization uses `NOTARY_APPLE_ID`, `NOTARY_TEAM_ID`, and `NOTARY_PASSWORD`. Rune updater signing uses `RUNE_SIGNING_PRIVATE_KEY` and `OPUL_RUNE_UPDATE_PUBKEY`. If those secrets are unset, the workflow still publishes the DMGs and skips signed update archives. Do not describe ad-hoc signed packages as notarized.

### Rotating the updater key

The public key in `src-rune/resources/rune-update.json` must match the private key in the secrets. Installed copies trust only the key they shipped with, so a rotation strands every earlier build: those users must download the next release by hand. Rotate only when the private key is lost or exposed. Commit only the new public key, and say in the release notes that this release must be installed manually.

The current packaged public key is the development placeholder `RWT8iRVV0REtfQVx6fR88brgQ352XvdZFwPAXLDXioHhoBFcM6QbHd1M`.
