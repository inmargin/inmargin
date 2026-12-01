#!/usr/bin/env bash
# Dev build on a Mac, also over SSH: builds "InMargin Dev.app", signs it with a local dev certificate, installs it in
# /Applications and opens it. A stable signature is what makes macOS keep the Accessibility and Screen Recording
# permissions across rebuilds; an ad-hoc one changes with every build. "inmargin Dev" (dev.inmargin.app.dev) is an app
# of its own next to a release, with its own folder (~/Library/Application Support/inmargin Dev) and a test door on
# 127.0.0.1:41718 (src-tauri/src/debug.rs).
#
# Once per Mac: `scripts/dev-build.sh --setup` makes a self-signed "inmargin Dev" code-signing certificate in a keychain
# of its own (~/Library/Keychains/inmargin-dev.keychain-db; its password guards nothing but this certificate), so
# signing works from SSH without the login keychain's password.
#
#   INMARGIN_API_URL=… INMARGIN_AUTH_URL=… apps/desktop/scripts/dev-build.sh
set -euo pipefail

KC="$HOME/Library/Keychains/inmargin-dev.keychain-db"
KC_PASS="inmargin-dev"
NAME="inmargin Dev"            # the signing certificate's name (renaming it would reset macOS permissions)
PRODUCT="InMargin Dev"
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"

if [ "${1:-}" = "--setup" ]; then
  d="$(mktemp -d)"; trap 'rm -rf "$d"' EXIT
  /usr/bin/openssl req -x509 -newkey rsa:2048 -keyout "$d/key.pem" -out "$d/cert.pem" -days 3650 -nodes -subj "/CN=$NAME" \
    -addext "extendedKeyUsage=codeSigning" -addext "keyUsage=critical,digitalSignature" -addext "basicConstraints=critical,CA:false"
  /usr/bin/openssl pkcs12 -export -out "$d/dev.p12" -inkey "$d/key.pem" -in "$d/cert.pem" -passout pass:x -name "$NAME"
  [ -f "$KC" ] || security create-keychain -p "$KC_PASS" "$KC"
  security unlock-keychain -p "$KC_PASS" "$KC"
  security set-keychain-settings "$KC"
  security import "$d/dev.p12" -k "$KC" -P x -T /usr/bin/codesign
  security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$KC_PASS" "$KC" >/dev/null
  current=(); while IFS= read -r k; do current+=("$k"); done < <(security list-keychains -d user | tr -d ' "')
  security list-keychains -d user -s "${current[@]}" "$KC"
  echo "✓ $NAME ready"; exit 0
fi

cd "$(dirname "$0")/../src-tauri"
[ -f icons/icon.icns ] || cargo tauri icon icons/icon.png -o icons >/dev/null
IDENTITY="-"
if [ -f "$KC" ]; then
  security unlock-keychain -p "$KC_PASS" "$KC"
  IDENTITY="$(security find-identity -p codesigning "$KC" | sed -n "s/.*) \([0-9A-F]\{40\}\) \"$NAME\".*/\1/p" | head -1)"
fi
[ "$IDENTITY" = "-" ] && echo "! no dev certificate (run --setup): ad-hoc signature, permissions reset on every build" >&2
BUILT="../target/release/bundle/macos/$PRODUCT.app"
rm -rf "$BUILT"
LOG="$(mktemp)"
if ! INMARGIN_APP="$NAME" APPLE_SIGNING_IDENTITY="$IDENTITY" cargo tauri build --bundles app \
  --config '{"productName": "InMargin Dev", "identifier": "dev.inmargin.app.dev"}' >"$LOG" 2>&1; then
  grep -E "^error|-->|^\s+\||^\s+= " "$LOG" | head -60; echo "✗ build failed (full log: $LOG)"; exit 1
fi
grep -E "^warning: unused|Finished" "$LOG" || true
APP="/Applications/$PRODUCT.app"
osascript -e "quit app \"$PRODUCT\"" 2>/dev/null || true
sleep 1; pkill -f "$APP/Contents/MacOS" || true
rm -rf "$APP" && cp -R "$BUILT" /Applications/
open -a "$APP"
echo "✓ installed $APP ($IDENTITY)"
