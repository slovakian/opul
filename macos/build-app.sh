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

stage_look_template() {
    local dest="$1"
    rm -rf "$dest"
    mkdir -p "$dest/sdk" "$dest/desktop" "$dest/starter" "$dest/orbit"
    for f in "$ROOT"/sdk/*; do
        local base
        base="$(basename "$f")"
        [[ "$base" == *_tests.blood || "$base" == *_spec.blood ]] && continue
        cp -R "$f" "$dest/sdk/$base"
    done
    for f in "$ROOT"/desktop/*; do
        local base
        base="$(basename "$f")"
        [[ "$base" == *_tests.blood || "$base" == *_spec.blood ]] && continue
        cp -R "$f" "$dest/desktop/$base"
    done
    cp "$ROOT/looks/starter/main.blood" "$dest/starter/main.blood"
    cp "$ROOT/looks/starter/AGENTS.md" "$dest/AGENTS.md"
    cp "$ROOT/looks/examples/orbit/main.blood" "$dest/orbit/main.blood"
    if [[ -f "$ROOT/macos/look-template.lock" ]]; then
        cp "$ROOT/macos/look-template.lock" "$dest/package.lock"
    elif [[ -f "$ROOT/package.lock" ]]; then
        cp "$ROOT/package.lock" "$dest/package.lock"
    fi
}

SIGN_ID="$(detect_codesign_identity)"
echo "Signing identity: $SIGN_ID"

echo "1/6 Building headless Opul Core engine + CLI (torr.main)..."
if [[ "${SKIP_BLOOD_BUILD:-0}" != "1" ]]; then
    BLOOD_CPU=native blood build torr.main --opt 3 --lto thin -o "$ROOT/opul"
fi

echo "2/6 Building thin macOS Opul Shell supervisor (opul_shell.main)..."
if [[ "${SKIP_BLOOD_BUILD:-0}" != "1" ]]; then
    BLOOD_CPU=native blood build opul_shell.main --opt 3 --lto thin -o "$ROOT/opul-shell"
fi

echo "3/6 Building built-in Looks (Default + Classic Mac)..."
mkdir -p "$ROOT/looks/default/build" "$ROOT/looks/classic-mac/build"
if [[ "${SKIP_BLOOD_BUILD:-0}" != "1" ]]; then
    BLOOD_CPU=native blood build opul_look_default.main --opt 3 --lto thin -o "$ROOT/looks/default/build/look"
    BLOOD_CPU=native blood build opul_look_classic_mac.main --opt 3 --lto thin -o "$ROOT/looks/classic-mac/build/look"
fi

if [[ "${SKIP_HOME_INSTALL:-0}" != "1" ]]; then
    mkdir -p "$HOME/.local/bin" "$HOME/.local/share/opul/looks/default/build" "$HOME/.local/share/opul/looks/classic-mac/build"
    rm -f "$HOME/.local/bin/opul" "$HOME/.local/bin/bt" "$HOME/.local/bin/torr" "$HOME/.local/bin/opul-shell"
    install -m 755 "$ROOT/opul" "$HOME/.local/bin/opul"
    sign_macho "$HOME/.local/bin/opul" || true
    ln -sf "$HOME/.local/bin/opul" "$HOME/.local/bin/bt"
    ln -sf "$HOME/.local/bin/opul" "$HOME/.local/bin/torr"

    install -m 755 "$ROOT/opul-shell" "$HOME/.local/bin/opul-shell"
    sign_macho "$HOME/.local/bin/opul-shell" || true

    cp "$ROOT/core/ui.html" "$HOME/.local/share/opul/ui.html"
    cp "$ROOT/looks/default/look.toml" "$HOME/.local/share/opul/looks/default/look.toml"
    install -m 755 "$ROOT/looks/default/build/look" "$HOME/.local/share/opul/looks/default/build/look"
    sign_macho "$HOME/.local/share/opul/looks/default/build/look" || true
    cp "$ROOT/looks/classic-mac/look.toml" "$HOME/.local/share/opul/looks/classic-mac/look.toml"
    install -m 755 "$ROOT/looks/classic-mac/build/look" "$HOME/.local/share/opul/looks/classic-mac/build/look"
    sign_macho "$HOME/.local/share/opul/looks/classic-mac/build/look" || true
    stage_look_template "$HOME/.local/share/opul/look-template"
fi

echo "4/6 Building AppIcon.icns from macos/AppIcon.png..."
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

echo "5/6 Assembling pure-Blood Opul.app bundle (Shell + Core + Built-in Looks + Look SDK template)..."
APP_BUNDLE="$STAGE/Opul.app"
mkdir -p \
    "$APP_BUNDLE/Contents/MacOS" \
    "$APP_BUNDLE/Contents/Resources/looks/default/build" \
    "$APP_BUNDLE/Contents/Resources/looks/classic-mac/build"
cp "$ROOT/macos/Info.plist" "$APP_BUNDLE/Contents/Info.plist"
cp "$STAGE/AppIcon.icns" "$APP_BUNDLE/Contents/Resources/AppIcon.icns"
cp "$ROOT/core/ui.html" "$APP_BUNDLE/Contents/Resources/ui.html"
cp "$ROOT/looks/default/look.toml" "$APP_BUNDLE/Contents/Resources/looks/default/look.toml"
install -m 755 "$ROOT/looks/default/build/look" "$APP_BUNDLE/Contents/Resources/looks/default/build/look"
cp "$ROOT/looks/classic-mac/look.toml" "$APP_BUNDLE/Contents/Resources/looks/classic-mac/look.toml"
install -m 755 "$ROOT/looks/classic-mac/build/look" "$APP_BUNDLE/Contents/Resources/looks/classic-mac/build/look"
stage_look_template "$APP_BUNDLE/Contents/Resources/look-template"
install -m 755 "$ROOT/opul-shell" "$APP_BUNDLE/Contents/MacOS/Opul"
install -m 755 "$ROOT/opul" "$APP_BUNDLE/Contents/MacOS/opul-cli"

echo "6/6 Signing inside-out and installing $APP_DEST..."
sign_macho "$APP_BUNDLE/Contents/MacOS/opul-cli"
sign_macho "$APP_BUNDLE/Contents/Resources/looks/default/build/look"
sign_macho "$APP_BUNDLE/Contents/Resources/looks/classic-mac/build/look"
sign_macho "$APP_BUNDLE/Contents/MacOS/Opul"
sign_macho "$APP_BUNDLE"
rm -rf "$APP_DEST"
ditto "$APP_BUNDLE" "$APP_DEST"

LSREGISTER="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
if [[ -x "$LSREGISTER" && ( "$APP_DEST" == "/Applications/"* || "$APP_DEST" == "$HOME/Applications/"* ) ]]; then
    "$LSREGISTER" -f "$APP_DEST" >/dev/null 2>&1 || true
fi

echo "Installed: $APP_DEST"
du -sh "$APP_DEST"
ls -lh "$APP_DEST/Contents/MacOS" "$APP_DEST/Contents/Resources/looks/default/build" "$APP_DEST/Contents/Resources/looks/classic-mac/build"
