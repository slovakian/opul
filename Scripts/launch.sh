#!/usr/bin/env bash
# Launch the packaged Rune app. Isolated filler directories are the default.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
exec "$ROOT_DIR/Scripts/launch-rune.sh" "$@"
