#!/usr/bin/env bash
# Package a single-architecture Rune disk image from Scripts/package-rune.sh.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

BUILD_CONF="release"
CHANNEL="${CHANNEL:-${OPUL_CHANNEL:-stable}}"
RAW_TARGET=""

usage() {
  cat <<'EOF'
Usage: Scripts/package-rune-dmg.sh [OPTIONS] [debug|release] [stable|nightly] [TARGET]

TARGET may be aarch64-apple-darwin, x86_64-apple-darwin, arm64, or x64.

Builds a Rune .app with Scripts/package-rune.sh, wraps it in a UDZO disk image,
and verifies architecture, signatures, and built-in media tools.

Environment matches Scripts/package-rune.sh. Optional notarization uses
NOTARY_APPLE_ID / APPLE_ID, NOTARY_TEAM_ID / APPLE_TEAM_ID, and
NOTARY_PASSWORD / APPLE_PASSWORD when all three are present.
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
    *)
      echo "Unknown option: $1" >&2
      usage >&2
      exit 1
      ;;
  esac
done

case "$CHANNEL" in
  stable) APP_NAME="Opul Rune"; DMG_PREFIX="Opul-Rune" ;;
  nightly) APP_NAME="Opul Rune Nightly"; DMG_PREFIX="Opul-Rune-Nightly" ;;
  *) echo "Unsupported channel: $CHANNEL" >&2; exit 1 ;;
esac

case "${RAW_TARGET:-}" in
  aarch64-apple-darwin|arm64|aarch64) ARCH_SUFFIX="arm64" ;;
  x86_64-apple-darwin|x86_64|x64|intel) ARCH_SUFFIX="x64" ;;
  "")
    if [[ "$(uname -m)" == "arm64" || "$(uname -m)" == "aarch64" ]]; then
      ARCH_SUFFIX="arm64"
    else
      ARCH_SUFFIX="x64"
    fi
    ;;
  *) echo "Unsupported target: $RAW_TARGET" >&2; exit 1 ;;
esac

ARGS=("$BUILD_CONF" "$CHANNEL")
if [[ -n "$RAW_TARGET" ]]; then
  ARGS+=("$RAW_TARGET")
fi
APP_SRC="$(Scripts/package-rune.sh "${ARGS[@]}")"
STAGE="$(mktemp -d "${TMPDIR:-/tmp}/opul-rune-dmg.XXXXXX")"
cleanup() { rm -rf "$STAGE"; }
trap cleanup EXIT
ditto "$APP_SRC" "$STAGE/${APP_NAME}.app"
OUT_DMG="$ROOT_DIR/${DMG_PREFIX}-${ARCH_SUFFIX}.dmg"
rm -f "$OUT_DMG"
hdiutil create -volname "$APP_NAME" -srcfolder "$STAGE" -ov -format UDZO "$OUT_DMG" >/dev/null
cp "$OUT_DMG" "$ROOT_DIR/${DMG_PREFIX}.dmg"

MOUNT_DIR=$(mktemp -d "${TMPDIR:-/tmp}/opul-rune-dmg-mount.XXXXXX")
detach() {
  hdiutil detach "$MOUNT_DIR" -force >/dev/null 2>&1 || true
  rm -rf "$MOUNT_DIR"
}
trap 'detach; cleanup' EXIT
hdiutil attach -nobrowse -readonly -mountpoint "$MOUNT_DIR" "$OUT_DMG" >/dev/null
APP_IN_DMG="$MOUNT_DIR/${APP_NAME}.app"
[[ -d "$APP_IN_DMG" ]] || { echo "${APP_NAME}.app missing in mounted DMG." >&2; exit 1; }
python3 "$ROOT_DIR/tools/verify_rune_package.py" "$APP_IN_DMG" "$ARCH_SUFFIX" --dmg "$OUT_DMG"

APPLE_ID="${NOTARY_APPLE_ID:-${APPLE_ID:-}}"
APPLE_TEAM_ID="${NOTARY_TEAM_ID:-${APPLE_TEAM_ID:-}}"
APPLE_PASSWORD="${NOTARY_PASSWORD:-${APPLE_PASSWORD:-}}"
if [[ -n "$APPLE_ID" && -n "$APPLE_TEAM_ID" && -n "$APPLE_PASSWORD" ]]; then
  xcrun notarytool submit "$OUT_DMG" \
    --apple-id "$APPLE_ID" \
    --team-id "$APPLE_TEAM_ID" \
    --password "$APPLE_PASSWORD" \
    --wait
  xcrun stapler staple "$OUT_DMG"
else
  echo "Notarization skipped: NOTARY_APPLE_ID, NOTARY_TEAM_ID, and NOTARY_PASSWORD are not all set." >&2
fi

echo "Built and verified $OUT_DMG (arch: $ARCH_SUFFIX, channel: $CHANNEL, profile: $BUILD_CONF)"
