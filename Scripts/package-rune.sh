#!/usr/bin/env bash
# Build a macOS Rune app bundle. Debug host packages stay at .build/rune/Opul Rune.app
# so existing journey scripts keep working. Release, Nightly, and cross-architecture
# packages write beside that default without replacing the Tauri app.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

BUILD_CONF="debug"
CHANNEL="${CHANNEL:-${OPUL_CHANNEL:-stable}}"
RAW_TARGET=""

usage() {
  cat <<'EOF'
Usage: Scripts/package-rune.sh [OPTIONS] [debug|release] [stable|nightly] [TARGET]

Options:
  -t, --target <TARGET>    Target triple or architecture (aarch64-apple-darwin,
                           x86_64-apple-darwin, arm64, x64)
  -c, --channel <CHANNEL>  Release channel (stable, nightly; default: stable)
  -d, --debug              Build a debug bundle (default)
  -r, --release            Build a release bundle
  -h, --help               Show this help message

Environment:
  CHANNEL / OPUL_CHANNEL   Release channel
  TARGET / ARCH            Target triple or architecture
  MARKETING_VERSION        Bundle version (default: 0.1.0)
  APPLE_SIGNING_IDENTITY   Code signing identity (defaults to ad-hoc "-")
  OPUL_RUNE_UPDATE_PUBKEY  Packaged minisign public key override
  RUNE_APP_DIR             Output .app path override
  CARGO_TARGET_DIR         Cargo target directory
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --channel=*) CHANNEL="${1#*=}"; shift ;;
    --channel|-c) CHANNEL="${2:-}"; shift 2 ;;
    --target=*) RAW_TARGET="${1#*=}"; shift ;;
    --target|-t) RAW_TARGET="${2:-}"; shift 2 ;;
    --debug|-d) BUILD_CONF="debug"; shift ;;
    --release|-r) BUILD_CONF="release"; shift ;;
    --help|-h) usage; exit 0 ;;
    debug|release) BUILD_CONF="$1"; shift ;;
    stable|nightly) CHANNEL="$1"; shift ;;
    aarch64-apple-darwin|x86_64-apple-darwin|arm64|aarch64|x86_64|x64|intel)
      RAW_TARGET="$1"; shift ;;
    universal-apple-darwin|universal)
      echo "Built-in tools require separate arm64 and x64 Rune installers." >&2
      exit 1
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

case "$CHANNEL" in
  stable)
    APP_NAME="Opul Rune"
    BUNDLE_ID="com.opul.rune"
    ;;
  nightly)
    APP_NAME="Opul Rune Nightly"
    BUNDLE_ID="com.opul.rune.nightly"
    ;;
  *)
    echo "Unsupported channel: $CHANNEL (expected stable or nightly)" >&2
    exit 1
    ;;
esac

if [[ -z "$RAW_TARGET" ]]; then
  RAW_TARGET="${TARGET:-${ARCH:-}}"
fi

case "${RAW_TARGET:-}" in
  aarch64-apple-darwin|arm64|aarch64)
    TARGET_TRIPLE="aarch64-apple-darwin"
    ARCH_SUFFIX="arm64"
    EXPECTED_LIPO_ARCH="arm64"
    FFMPEG_ARCH="arm64"
    ;;
  x86_64-apple-darwin|x86_64|x64|intel)
    TARGET_TRIPLE="x86_64-apple-darwin"
    ARCH_SUFFIX="x64"
    EXPECTED_LIPO_ARCH="x86_64"
    FFMPEG_ARCH="x64"
    ;;
  "")
    HOST_ARCH="$(uname -m)"
    if [[ "$HOST_ARCH" == "arm64" || "$HOST_ARCH" == "aarch64" ]]; then
      TARGET_TRIPLE="aarch64-apple-darwin"
      ARCH_SUFFIX="arm64"
      EXPECTED_LIPO_ARCH="arm64"
      FFMPEG_ARCH="arm64"
    else
      TARGET_TRIPLE="x86_64-apple-darwin"
      ARCH_SUFFIX="x64"
      EXPECTED_LIPO_ARCH="x86_64"
      FFMPEG_ARCH="x64"
    fi
    ;;
  *)
    echo "Unsupported target: $RAW_TARGET" >&2
    exit 1
    ;;
esac

VERSION="${MARKETING_VERSION:-0.1.0}"
IDENTITY="${APPLE_SIGNING_IDENTITY:--}"
BUILD_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}"
DEFAULT_DEBUG_HOST=0
if [[ "$BUILD_CONF" == "debug" && "$CHANNEL" == "stable" && -z "${RUNE_APP_DIR:-}" ]]; then
  HOST_ARCH="$(uname -m)"
  if [[ "$TARGET_TRIPLE" == "aarch64-apple-darwin" && ( "$HOST_ARCH" == "arm64" || "$HOST_ARCH" == "aarch64" ) ]] \
    || [[ "$TARGET_TRIPLE" == "x86_64-apple-darwin" && "$HOST_ARCH" == "x86_64" ]]; then
    DEFAULT_DEBUG_HOST=1
  fi
fi
if [[ -n "${RUNE_APP_DIR:-}" ]]; then
  APP_DIR="$RUNE_APP_DIR"
elif [[ "$DEFAULT_DEBUG_HOST" == 1 ]]; then
  APP_DIR="$ROOT_DIR/.build/rune/Opul Rune.app"
else
  APP_DIR="$ROOT_DIR/.build/rune/${APP_NAME}-${ARCH_SUFFIX}.app"
fi

export MACOSX_DEPLOYMENT_TARGET=13.0
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"

CARGO_ARGS=(build --locked -p opul-rune --target "$TARGET_TRIPLE" --target-dir "$BUILD_DIR")
if [[ "$BUILD_CONF" == "release" ]]; then
  CARGO_ARGS+=(--release)
fi
cargo "${CARGO_ARGS[@]}" >&2

BINARY="$BUILD_DIR/$TARGET_TRIPLE/$BUILD_CONF/opul-rune"
if [[ ! -x "$BINARY" ]]; then
  BINARY="$BUILD_DIR/$BUILD_CONF/opul-rune"
fi
[[ -x "$BINARY" ]] || { echo "Missing Rune binary at $BINARY" >&2; exit 1; }

rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"
cp "$BINARY" "$APP_DIR/Contents/MacOS/opul-rune"
chmod 755 "$APP_DIR/Contents/MacOS/opul-rune"
cp src-rune/resources/rune-resources.json src-rune/LICENSE-Rune src-rune/NOTICE.md \
  "$APP_DIR/Contents/Resources/"

PUBKEY="${OPUL_RUNE_UPDATE_PUBKEY:-}"
if [[ -z "$PUBKEY" ]]; then
  PUBKEY="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["pubkey"])' src-rune/resources/rune-update.json)"
fi
python3 - "$APP_DIR/Contents/Resources/rune-update.json" "$APP_NAME" "$BUNDLE_ID" "$CHANNEL" "$VERSION" "$PUBKEY" <<'PY'
import json, sys
path, application, identifier, channel, version, pubkey = sys.argv[1:]
payload = {
    "application": application,
    "identifier": identifier,
    "channel": channel,
    "version": version,
    "feed": "https://github.com/slovakian/opul/releases/latest/download/rune-latest.json",
    "nightly_feed": "https://github.com/slovakian/opul/releases/download/nightly/rune-nightly.json",
    "pubkey": pubkey,
}
with open(path, "w", encoding="utf-8") as handle:
    json.dump(payload, handle, indent=2)
    handle.write("\n")
PY

"$ROOT_DIR/Scripts/fetch_ffmpeg.sh" "$FFMPEG_ARCH" >&2
mkdir -p "$APP_DIR/Contents/Resources/media-tools"
cp -R src-tauri/resources/media-tools/. "$APP_DIR/Contents/Resources/media-tools/"
chmod 755 "$APP_DIR/Contents/Resources/media-tools/ffmpeg" "$APP_DIR/Contents/Resources/media-tools/ffprobe"
mkdir -p "$APP_DIR/Contents/Resources/emoji"
cp src-rune/resources/emoji/LICENSE-emojibase src-rune/resources/emoji/LICENSE-frimousse \
  src-rune/resources/emoji/README.md "$APP_DIR/Contents/Resources/emoji/"
cp assets/AppIcon-macOS.png "$APP_DIR/Contents/Resources/AppIcon.png"

cat > "$APP_DIR/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>opul-rune</string>
  <key>CFBundleIdentifier</key><string>${BUNDLE_ID}</string>
  <key>CFBundleName</key><string>${APP_NAME}</string>
  <key>CFBundleDisplayName</key><string>${APP_NAME}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>${VERSION}</string>
  <key>CFBundleVersion</key><string>${VERSION}</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
</dict></plist>
PLIST

sign_path() {
  local path="$1"
  if [[ "$IDENTITY" == "-" ]]; then
    codesign --force --sign - "$path"
  else
    codesign --force --options runtime --timestamp --sign "$IDENTITY" "$path"
  fi
}

sign_path "$APP_DIR/Contents/Resources/media-tools/ffmpeg" >&2
sign_path "$APP_DIR/Contents/Resources/media-tools/ffprobe" >&2
sign_path "$APP_DIR/Contents/MacOS/opul-rune" >&2
if [[ "$IDENTITY" == "-" ]]; then
  codesign --force --sign - "$APP_DIR" >&2
else
  codesign --force --options runtime --timestamp --sign "$IDENTITY" "$APP_DIR" >&2
fi
codesign --verify --deep --strict "$APP_DIR" >&2

ACTUAL_ARCH=$(lipo -archs "$APP_DIR/Contents/MacOS/opul-rune" | tr ' ' '\n' | sort | xargs)
if [[ "$ACTUAL_ARCH" != "$EXPECTED_LIPO_ARCH" ]]; then
  echo "Architecture mismatch: expected $EXPECTED_LIPO_ARCH, got $ACTUAL_ARCH" >&2
  exit 1
fi
"$ROOT_DIR/Scripts/verify_ffmpeg.sh" "$APP_DIR/Contents/Resources/media-tools" "$ARCH_SUFFIX" >&2
python3 "$ROOT_DIR/tools/verify_rune_package.py" "$APP_DIR" "$ARCH_SUFFIX" >&2
printf '%s\n' "$APP_DIR"
