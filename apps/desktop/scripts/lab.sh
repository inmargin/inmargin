#!/usr/bin/env bash
# Builds and opens the lab app (lab/Lab.swift) on a Mac: ~/Applications/inmargin Lab.app.
set -euo pipefail
cd "$(dirname "$0")/../lab"
APP="$HOME/Applications/inmargin Lab.app"
mkdir -p "$APP/Contents/MacOS"
swiftc -O -o "$APP/Contents/MacOS/inmargin Lab" Lab.swift -framework AppKit -framework WebKit -framework Network
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleExecutable</key><string>inmargin Lab</string>
  <key>CFBundleIdentifier</key><string>dev.inmargin.lab</string>
  <key>CFBundleName</key><string>inmargin Lab</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>NSPrincipalClass</key><string>NSApplication</string>
</dict></plist>
PLIST
codesign -s - --force "$APP" >/dev/null 2>&1 || true
pkill -f "inmargin Lab.app/Contents/MacOS" || true
while pgrep -f "inmargin Lab.app/Contents/MacOS" >/dev/null; do sleep 0.2; done
open "$APP"
curl -sf --retry 60 --retry-delay 1 --retry-all-errors http://127.0.0.1:41717/sent >/dev/null   # its door is open
echo "✓ lab: $APP (http://127.0.0.1:41717)"
