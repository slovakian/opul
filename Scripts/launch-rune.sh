#!/usr/bin/env bash
# Launch a packaged Rune app against isolated filler directories.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP="${1:-$ROOT_DIR/.build/rune/Opul Rune.app}"
EXEC="$APP/Contents/MacOS/opul-rune"
[[ -x "$EXEC" ]] || { echo "Package the Rune app first ($EXEC not found)." >&2; exit 1; }

DATA_DIR="${OPUL_RUNE_DATA_DIR:-$ROOT_DIR/.build/rune/manual/data}"
DOWNLOAD_DIR="${OPUL_RUNE_DOWNLOAD_DIR:-$ROOT_DIR/.build/rune/manual/Downloads}"
mkdir -p "$DATA_DIR" "$DOWNLOAD_DIR"
echo "Rune data: $DATA_DIR"
echo "Rune downloads: $DOWNLOAD_DIR"
exec env OPUL_RUNE_DATA_DIR="$DATA_DIR" OPUL_RUNE_DOWNLOAD_DIR="$DOWNLOAD_DIR" \
  "$EXEC"
