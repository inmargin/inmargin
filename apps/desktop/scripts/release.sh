#!/usr/bin/env bash
# Builds, signs (Developer ID) and notarizes InMargin, and makes the .dmg people install.
# Run on a Mac, in Terminal (codesign needs the login keychain unlocked, which an SSH session doesn't have), or in CI
# (.github/workflows/desktop-release.yml).
#
# Once per Mac:
#   - "Developer ID Application" certificate in the login keychain
#   - xcrun notarytool store-credentials inmargin-notary --apple-id <you> --team-id <TEAM> --password <app-specific>
#   - cargo install tauri-cli --version "^2" --locked
# Each release: bump "version" in src-tauri/tauri.conf.json (and Cargo.toml), then run this. A fresh install points at
# INMARGIN_API_URL / INMARGIN_AUTH_URL (default: the hosted inmargin.dev); people can change them in Settings.
# APPLE_ID / APPLE_APP_PASSWORD / APPLE_TEAM_ID replace the stored notary profile (CI). With TAURI_SIGNING_PRIVATE_KEY
# (and _PASSWORD) it also makes the signed update package.
set -euo pipefail

SCRIPTS="$(cd "$(dirname "$0")" && pwd)"
cd "$SCRIPTS/../src-tauri"
export INMARGIN_API_URL="${INMARGIN_API_URL:-https://api.inmargin.dev}"
export INMARGIN_AUTH_URL="${INMARGIN_AUTH_URL:-https://auth.inmargin.dev}"
if [ -n "${APPLE_ID:-}" ]; then
  NOTARY=(--apple-id "$APPLE_ID" --password "${APPLE_APP_PASSWORD:?}" --team-id "${APPLE_TEAM_ID:?}")
else
  NOTARY=(--keychain-profile "${NOTARY_PROFILE:-inmargin-notary}")
fi
IDENTITY="${SIGNING_IDENTITY:-$(security find-identity -v -p codesigning | sed -n 's/.*"\(Developer ID Application: [^"]*\)".*/\1/p' | head -1)}"
[ -n "$IDENTITY" ] || { echo "no 'Developer ID Application' certificate in the keychain" >&2; exit 1; }
VERSION="$(/usr/bin/python3 -c 'import json; print(json.load(open("tauri.conf.json"))["version"])')"
APP="../target/release/bundle/macos/InMargin.app"
OUT="../target/release/dist"
DMG="$OUT/InMargin-$VERSION.dmg"

echo "→ InMargin $VERSION, signed by: $IDENTITY, for $INMARGIN_API_URL"
APPLE_SIGNING_IDENTITY="$IDENTITY" cargo tauri build --bundles app

notarize() {   # $1: a .zip or .dmg
  xcrun notarytool submit "$1" "${NOTARY[@]}" --wait --timeout 30m | tee "$OUT/notary.log"
  grep -q "status: Accepted" "$OUT/notary.log" || { echo "notarization failed: see $OUT/notary.log" >&2; exit 1; }
}

staple() {     # the ticket can take a moment to reach Apple's CDN, and the lookup sometimes drops: retry
  for i in 1 2 3 4 5; do xcrun stapler staple "$1" && return; echo "staple failed, retrying in $((i * 15)) s" >&2; sleep $((i * 15)); done
  return 1
}

rm -rf "$OUT" && mkdir -p "$OUT/stage"
echo "→ notarizing the app"
ditto -c -k --keepParent "$APP" "$OUT/app.zip"
notarize "$OUT/app.zip"
staple "$APP"

echo "→ disk image"
ditto "$APP" "$OUT/stage/InMargin.app"
swift "$SCRIPTS/applications-alias.swift" "$OUT/stage"   # an alias with the folder icon, not a bare symlink
hdiutil create -volname "InMargin" -srcfolder "$OUT/stage" -ov -format UDZO "$DMG" >/dev/null
codesign --sign "$IDENTITY" --timestamp "$DMG"
notarize "$DMG"
staple "$DMG"
spctl -a -t open --context context:primary-signature -v "$DMG"
echo "✓ $DMG"

# The in-app update: the notarized, stapled app as a .tar.gz, signed with the updater key (TAURI_SIGNING_PRIVATE_KEY
# and its password; CI has them). The release's latest.json points at it.
if [ -n "${TAURI_SIGNING_PRIVATE_KEY:-}" ]; then
  tar -czf "$OUT/InMargin.app.tar.gz" -C "$(dirname "$APP")" InMargin.app
  cargo tauri signer sign "$OUT/InMargin.app.tar.gz" >/dev/null
  echo "✓ $OUT/InMargin.app.tar.gz (+ .sig)"
fi
