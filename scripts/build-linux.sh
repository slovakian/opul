#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
BIN_DIR="${HOME}/.local/bin"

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

mkdir -p "${BIN_DIR}"
cd "${ROOT_DIR}"

echo "[1/2] Checking Blood sources..."
blood check

echo "[2/2] Building release binary (opul)..."
blood build torr.main --release -o "${BIN_DIR}/opul"
ln -sf "${BIN_DIR}/opul" "${BIN_DIR}/bt"
ln -sf "${BIN_DIR}/opul" "${BIN_DIR}/torr"

echo "Installed:"
echo "  ${BIN_DIR}/opul"
echo "  ${BIN_DIR}/bt -> opul"
echo "  ${BIN_DIR}/torr -> opul"
echo "Run 'opul daemon' to start the daemon."
