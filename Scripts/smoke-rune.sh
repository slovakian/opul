#!/usr/bin/env bash
# Launch a packaged Rune app with isolated filler directories and confirm a window appears.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP="${1:-$ROOT_DIR/.build/rune/Opul Rune.app}"
EXEC="$APP/Contents/MacOS/opul-rune"
[[ -x "$EXEC" ]] || { echo "Package the Rune app first ($EXEC not found)." >&2; exit 1; }

SMOKE_DIR="$(mktemp -d "${TMPDIR:-/tmp}/opul-rune-smoke.XXXXXX")"
cleanup() {
  if [[ -n "${SMOKE_PID:-}" ]]; then
    kill "$SMOKE_PID" 2>/dev/null || true
    wait "$SMOKE_PID" 2>/dev/null || true
  fi
}
trap cleanup EXIT

env PATH="/usr/bin:/bin:/usr/sbin:/sbin" \
  OPUL_RUNE_DATA_DIR="$SMOKE_DIR/data" \
  OPUL_RUNE_DOWNLOAD_DIR="$SMOKE_DIR/Downloads" \
  OPUL_RUNE_STATE_OUTPUT="$SMOKE_DIR/stopped.json" \
  "$EXEC" >"$SMOKE_DIR/launch.log" 2>&1 &
SMOKE_PID=$!

for _ in {1..40}; do
  if ! kill -0 "$SMOKE_PID" 2>/dev/null; then
    cat "$SMOKE_DIR/launch.log"
    exit 1
  fi
  if osascript -e "tell application \"System Events\" to exists window 1 of (first application process whose unix id is $SMOKE_PID)" 2>/dev/null | grep -q true; then
    osascript -e "tell application \"System Events\" to keystroke \"q\" using {command down}" >/dev/null
    wait "$SMOKE_PID" || true
    echo "Rune packaged app launched with isolated filler directories."
    echo "Smoke artifacts: $SMOKE_DIR"
    trap - EXIT
    exit 0
  fi
  sleep 0.5
done
echo "Rune packaged app did not open a window." >&2
cat "$SMOKE_DIR/launch.log" >&2
exit 1
