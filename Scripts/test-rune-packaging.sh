#!/usr/bin/env bash
# Check Rune packaging configuration without producing a full release.
set -euo pipefail
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

python3 - <<'PY'
import json
from pathlib import Path
identity = json.loads(Path("src-rune/resources/rune-update.json").read_text())
assert identity["feed"].endswith("/rune-latest.json"), identity
assert identity["nightly_feed"].endswith("/rune-nightly.json"), identity
assert identity["pubkey"], identity
notice = Path("src-rune/NOTICE.md").read_text()
assert "rune-kit" in notice
cargo = Path("src-rune/Cargo.toml").read_text()
assert "rune-kit" not in cargo
print("PASS: Rune update identity, attribution, and absence of a rune-kit dependency")
PY

node Scripts/generate-rune-updater-manifest.mjs \
  --version 0.2.0 \
  --channel stable \
  --arm64-sig $'untrusted comment: signature from minisign secret key\nTEST' \
  --x64-sig $'untrusted comment: signature from minisign secret key\nTEST' \
  --output /tmp/rune-latest-test.json
node Scripts/generate-rune-updater-manifest.mjs --validate /tmp/rune-latest-test.json
echo "PASS: generate-rune-updater-manifest.mjs writes and validates a stable manifest"

if node Scripts/generate-rune-updater-manifest.mjs \
  --version 0.2.0 \
  --arm64-sig placeholder \
  --x64-sig placeholder \
  --output /tmp/rune-latest-bad.json >/dev/null 2>&1; then
  echo "FAIL: placeholder signatures should be rejected" >&2
  exit 1
fi
echo "PASS: generate-rune-updater-manifest.mjs rejects unsigned manifests"
