#!/usr/bin/env bash
# Create a gzip-compressed tar of a Rune .app and sign it with minisign.
# Development packages can stay unsigned. Release publishing requires a real key.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

usage() {
  cat <<'EOF'
Usage: Scripts/sign-rune-update.sh APP_BUNDLE OUTPUT_TAR_GZ

Environment:
  RUNE_SIGNING_PRIVATE_KEY           minisign secret key text, or a path to that file
  RUNE_SIGNING_PRIVATE_KEY_PASSWORD  optional password for the secret key
  MINISIGN                           minisign executable (default: minisign)

Writes OUTPUT_TAR_GZ and OUTPUT_TAR_GZ.minisig. Does not invent a signing key.
EOF
}

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  usage
  exit 0
fi
APP="${1:?$(usage)}"
OUT="${2:?$(usage)}"
[[ -d "$APP" ]] || { echo "Missing app bundle: $APP" >&2; exit 1; }

MINISIGN_BIN="${MINISIGN:-minisign}"
if ! command -v "$MINISIGN_BIN" >/dev/null 2>&1; then
  echo "minisign is required to sign Rune updates. Install it, then retry." >&2
  exit 1
fi
if [[ -z "${RUNE_SIGNING_PRIVATE_KEY:-}" ]]; then
  echo "RUNE_SIGNING_PRIVATE_KEY is not set. Rune updates need a real minisign signature." >&2
  exit 1
fi

WORKDIR="$(mktemp -d "${TMPDIR:-/tmp}/opul-rune-sign.XXXXXX")"
cleanup() { rm -rf "$WORKDIR"; }
trap cleanup EXIT

KEY_FILE="$WORKDIR/rune.key"
if [[ -f "$RUNE_SIGNING_PRIVATE_KEY" ]]; then
  cp "$RUNE_SIGNING_PRIVATE_KEY" "$KEY_FILE"
else
  printf '%s\n' "$RUNE_SIGNING_PRIVATE_KEY" > "$KEY_FILE"
fi

mkdir -p "$(dirname "$OUT")"
tar -czf "$OUT" -C "$(dirname "$APP")" "$(basename "$APP")"

SIGN_ARGS=(-S -s "$KEY_FILE" -m "$OUT" -x "$OUT.minisig")
if [[ -n "${RUNE_SIGNING_PRIVATE_KEY_PASSWORD:-}" ]]; then
  printf '%s\n' "$RUNE_SIGNING_PRIVATE_KEY_PASSWORD" | "$MINISIGN_BIN" "${SIGN_ARGS[@]}"
else
  "$MINISIGN_BIN" "${SIGN_ARGS[@]}"
fi
echo "Signed $OUT"
