#!/usr/bin/env bash
set -euo pipefail

export PATH="$HOME/.blood/bin:$PATH"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APP_DEST="${1:-/Applications/Opul.app}"
STAGE="$(mktemp -d "${TMPDIR:-/tmp}/opul-app-build.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT

cd "$ROOT"

detect_codesign_identity() {
    if [[ -n "${CODESIGN_ID:-}" ]]; then
        printf '%s' "$CODESIGN_ID"
        return
    fi
    local ids id
    ids="$(security find-identity -v -p codesigning 2>/dev/null || true)"
    id="$(printf '%s\n' "$ids" | awk -F'"' '/Developer ID Application:/ { print $2; exit }')"
    if [[ -n "$id" ]]; then
        printf '%s' "$id"
        return
    fi
    id="$(printf '%s\n' "$ids" | awk -F'"' '/Apple Development:/ { print $2; exit }')"
    if [[ -n "$id" ]]; then
        printf '%s' "$id"
        return
    fi
    printf '%s' "-"
}

sign_macho() {
    local target="$1"
    if [[ "$SIGN_ID" == "Developer ID Application:"* ]]; then
        codesign --force --options runtime --timestamp --sign "$SIGN_ID" "$target" >/dev/null
    else
        codesign --force --sign "$SIGN_ID" "$target" >/dev/null
    fi
}

SIGN_ID="$(detect_codesign_identity)"
echo "Signing identity: $SIGN_ID"

echo "1/5 Building pure-Blood BitTorrent + Cast engine..."
if [[ "${SKIP_BLOOD_BUILD:-0}" != "1" ]]; then
    BLOOD_CPU=native blood build torr.main --opt 3 --lto thin -o "$ROOT/opul"
fi
mkdir -p "$HOME/.local/bin"
rm -f "$HOME/.local/bin/opul" "$HOME/.local/bin/bt" "$HOME/.local/bin/torr"
install -m 755 "$ROOT/opul" "$HOME/.local/bin/opul"
sign_macho "$HOME/.local/bin/opul" || true
ln -sf "$HOME/.local/bin/opul" "$HOME/.local/bin/bt"
ln -sf "$HOME/.local/bin/opul" "$HOME/.local/bin/torr"

echo "2/5 Building pure-Blood Metal GPU desktop app (zero Swift, zero WebView)..."
(cd "$ROOT/app" && BLOOD_CPU=native blood build torr_app.main --opt 3 --lto thin -o "$ROOT/opul-gui")
rm -f "$HOME/.local/bin/opul-gui"
install -m 755 "$ROOT/opul-gui" "$HOME/.local/bin/opul-gui"
sign_macho "$HOME/.local/bin/opul-gui" || true

echo "3/5 Building AppIcon.icns from macos/AppIcon.png..."
ICONSET="$STAGE/AppIcon.iconset"
mkdir -p "$ICONSET"
SRC_ICON="$ROOT/macos/AppIcon.png"
for entry in \
    "16:icon_16x16.png" "32:icon_16x16@2x.png" \
    "32:icon_32x32.png" "64:icon_32x32@2x.png" \
    "128:icon_128x128.png" "256:icon_128x128@2x.png" \
    "256:icon_256x256.png" "512:icon_256x256@2x.png" \
    "512:icon_512x512.png" "1024:icon_512x512@2x.png"; do
    px="${entry%%:*}"
    name="${entry#*:}"
    sips -z "$px" "$px" "$SRC_ICON" --out "$ICONSET/$name" >/dev/null
done
iconutil -c icns "$ICONSET" -o "$STAGE/AppIcon.icns"

echo "4/5 Assembling pure-Blood Opul.app bundle..."
APP_BUNDLE="$STAGE/Opul.app"
mkdir -p "$APP_BUNDLE/Contents/MacOS" "$APP_BUNDLE/Contents/Resources"
cp "$ROOT/macos/Info.plist" "$APP_BUNDLE/Contents/Info.plist"
cp "$STAGE/AppIcon.icns" "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
install -m 755 "$ROOT/opul-gui" "$APP_BUNDLE/Contents/MacOS/Opul"
install -m 755 "$ROOT/opul" "$APP_BUNDLE/Contents/MacOS/opul-cli"

echo "5/5 Signing inside-out and installing $APP_DEST..."
sign_macho "$APP_BUNDLE/Contents/MacOS/opul-cli"
sign_macho "$APP_BUNDLE/Contents/MacOS/Opul"
sign_macho "$APP_BUNDLE"
rm -rf "$APP_DEST"
ditto "$APP_BUNDLE" "$APP_DEST"

LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
if [[ -x "$LSREGISTER" ]]; then
    "$LSREGISTER" -f "$APP_DEST" >/dev/null 2>&1 || true
fi

echo "Installed: $APP_DEST"
du -sh "$APP_DEST"
ls -lh "$APP_DEST/Contents/MacOS"
