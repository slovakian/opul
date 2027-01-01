#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
BIN_DIR="${HOME}/.local/bin"
SHARE_DIR="${HOME}/.local/share/opul"

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "error: scripts/build-linux.sh must be run on Linux (detected: $(uname -s))" >&2
  exit 1
fi

if ! command -v blood >/dev/null 2>&1; then
  echo "error: blood compiler not found in PATH" >&2
  exit 1
fi

if ! command -v clang >/dev/null 2>&1 && ! command -v cc >/dev/null 2>&1; then
  echo "error: clang or cc not found in PATH" >&2
  exit 1
fi

# Verify OpenSSL development headers are installed
if ! pkg-config --exists openssl 2>/dev/null && [[ ! -f /usr/include/openssl/ssl.h ]]; then
  echo "error: OpenSSL development headers missing (install libssl-dev / openssl-devel)" >&2
  exit 1
fi

mkdir -p "${BIN_DIR}" "${SHARE_DIR}/look-template/sdk" "${SHARE_DIR}/look-template/desktop" "${SHARE_DIR}/look-template/starter" "${SHARE_DIR}/look-template/orbit"
cd "${ROOT_DIR}"

echo "[1/2] Checking Core & SDK Blood sources..."
blood check core sdk

echo "[2/2] Building release binary (opul)..."
blood build torr.main --release -o "${BIN_DIR}/opul"
ln -sf "${BIN_DIR}/opul" "${BIN_DIR}/bt"
ln -sf "${BIN_DIR}/opul" "${BIN_DIR}/torr"

cp "${ROOT_DIR}/core/ui.html" "${SHARE_DIR}/ui.html"
for f in "${ROOT_DIR}"/sdk/*; do
  base="$(basename "$f")"
  [[ "$base" == *_tests.blood || "$base" == *_spec.blood ]] && continue
  cp -R "$f" "${SHARE_DIR}/look-template/sdk/${base}"
done
for f in "${ROOT_DIR}"/desktop/*; do
  base="$(basename "$f")"
  [[ "$base" == *_tests.blood || "$base" == *_spec.blood ]] && continue
  cp -R "$f" "${SHARE_DIR}/look-template/desktop/${base}"
done
cp "${ROOT_DIR}/looks/starter/main.blood" "${SHARE_DIR}/look-template/starter/main.blood"
cp "${ROOT_DIR}/looks/starter/AGENTS.md" "${SHARE_DIR}/look-template/AGENTS.md"
cp "${ROOT_DIR}/looks/examples/orbit/main.blood" "${SHARE_DIR}/look-template/orbit/main.blood"
if [[ -f "${ROOT_DIR}/macos/look-template.lock" ]]; then
  cp "${ROOT_DIR}/macos/look-template.lock" "${SHARE_DIR}/look-template/package.lock"
fi

echo "Installed:"
echo "  ${BIN_DIR}/opul"
echo "  ${BIN_DIR}/bt -> opul"
echo "  ${BIN_DIR}/torr -> opul"
echo "Run 'opul daemon' to start the headless Core daemon."
