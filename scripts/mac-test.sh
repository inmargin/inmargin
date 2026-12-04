#!/usr/bin/env bash
# The desktop app on a throwaway Mac (a virtual machine, GitHub's runner): run it there, from this checkout. Never on a
# Mac someone uses: it writes to the system's permissions database, which needs System Integrity Protection off.
#   scripts/mac-test.sh up             everything below that isn't there yet: tools, backend, app, lab
#   scripts/mac-test.sh app            after a change in apps/desktop: builds, installs and opens "InMargin Dev"
#   scripts/mac-test.sh backend        after a change in the server: starts it again (fixed answers, no secrets)
#   scripts/mac-test.sh e2e [field…]   scripts/e2e.ts, with screenshots and a recording in .verify/
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
export PATH="$HOME/.bun/bin:$HOME/.cargo/bin:/opt/homebrew/opt/postgresql@17/bin:/opt/homebrew/bin:$PATH"
export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_INSTALL_CLEANUP=1 NONINTERACTIVE=1
export DATABASE_URL=postgres://inmargin:inmargin@localhost:5432/inmargin AUTH_DATABASE_URL=postgres://inmargin_auth:inmargin_auth@localhost:5432/inmargin
export REDIS_URL=redis://localhost:6379 BETTER_AUTH_SECRET=test-only-secret-0123456789abcdef0123 LLM_PROVIDER=fake
export AUTH_URL=http://localhost:41710 API_URL=http://localhost:41711 MCP_URL=http://localhost:41714 WEB_ORIGINS=http://localhost:41712
OUT="$PWD/.verify"; mkdir -p "$OUT"
APP="/Applications/InMargin Dev.app"
ready() { curl -sf --retry 60 --retry-delay 1 --retry-all-errors "$1"; }

tools() {
  local f missing=()
  for f in postgresql@17 redis ffmpeg jq; do [ -d "/opt/homebrew/opt/$f" ] || missing+=("$f"); done
  command -v cargo-tauri >/dev/null || missing+=(cargo-binstall)
  [ ${#missing[@]} = 0 ] || brew install --quiet "${missing[@]}"
  [ -d "/Applications/Google Chrome.app" ] || brew install --quiet --cask google-chrome
  command -v cargo >/dev/null || curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal
  command -v cargo-tauri >/dev/null || cargo binstall -y --quiet tauri-cli@^2
  command -v bun >/dev/null || curl -fsSL https://bun.sh/install | bash -s "bun-v$(sed -n 's/^bun = "\(.*\)"/\1/p' mise.toml)"
}

backend() {
  # Turned off without warning, it leaves a lock behind that stops the next start.
  pg_isready -q || { brew services stop postgresql@17 >/dev/null 2>&1 || true; rm -f /opt/homebrew/var/postgresql@17/postmaster.pid; }
  brew services start postgresql@17 >/dev/null; brew services start redis >/dev/null
  until pg_isready -q; do sleep 1; done
  if ! psql -q "$DATABASE_URL" -c "" 2>/dev/null; then
    psql -q postgres -c "CREATE ROLE inmargin SUPERUSER LOGIN PASSWORD 'inmargin'" -c "CREATE DATABASE inmargin OWNER inmargin"
    psql -q "$DATABASE_URL" -f docker/postgres-init.sql
  fi
  bun install --frozen-lockfile >/dev/null
  bun run db:migrate >/dev/null
  pkill -f 'bun apps/.*/src/index.ts' || true
  for s in auth api worker; do NODE_ENV=test nohup bun "apps/$s/src/index.ts" >"$OUT/$s.log" 2>&1 </dev/null & done
  for p in 41710 41711; do ready "http://localhost:$p/healthz" >/dev/null; done
}

# What a person does in System Settings.
allow() {
  local req approvals k s
  codesign -d -r- "$APP" 2>/dev/null | sed -n 's/^.*designated => //p' | csreq -r- -b "$OUT/req"
  req=$(xxd -p "$OUT/req" | tr -d '\n'); rm "$OUT/req"
  for s in Accessibility ScreenCapture ListenEvent PostEvent; do
    sudo sqlite3 "/Library/Application Support/com.apple.TCC/TCC.db" "INSERT OR REPLACE INTO access
      (service, client, client_type, auth_value, auth_reason, auth_version, csreq, indirect_object_identifier, flags)
      VALUES ('kTCCService$s', 'dev.inmargin.app.dev', 0, 2, 4, 1, X'$req', 'UNUSED', 0)"
  done
  # Or macOS asks, over the app being tested, whether it may go on capturing the screen.
  approvals="$HOME/Library/Group Containers/group.com.apple.replayd/ScreenCaptureApprovals.plist"
  mkdir -p "$(dirname "$approvals")"
  for k in dev.inmargin.app.dev "$APP/Contents/MacOS/inmargin" com.apple.sshd-session /usr/libexec/sshd-session; do defaults write "$approvals" "$k" -date "3024-01-01 00:00:00 +0000"; done
  killall cfprefsd replayd 2>/dev/null || true
  sudo pkill tccd || true
}

app() {
  [ -f "$HOME/Library/Keychains/inmargin-dev.keychain-db" ] || apps/desktop/scripts/dev-build.sh --setup
  INMARGIN_API_URL=$API_URL INMARGIN_AUTH_URL=$AUTH_URL apps/desktop/scripts/dev-build.sh
  if [ "$(ready http://127.0.0.1:41718/state | jq .trusted)" != true ]; then
    allow
    pkill -f "$APP/Contents/MacOS" || true
    sleep 2; open --stderr "$OUT/app.log" -a "$APP"
  fi
  ready http://127.0.0.1:41718/state | jq -c '{trusted, can_post, screens, idle_reason}'
}

e2e() {
  set -m   # or the recording ignores the interrupt that ends it
  ffmpeg -nostdin -y -f avfoundation -capture_cursor 1 -framerate 10 -i "Capture screen 0:none" \
    -c:v libx264 -preset ultrafast -pix_fmt yuv420p "$OUT/screen.mp4" >"$OUT/recording.log" 2>&1 &
  local rec=$! r=0
  SHOTS="$OUT" bun scripts/e2e.ts "$@" 2>&1 | tee "$OUT/e2e.log" || r=1
  kill -INT $rec 2>/dev/null || true; (sleep 20; kill -9 $rec) 2>/dev/null &
  wait $rec || true
  return $r
}

case "${1:-}" in
  up) tools; backend; app; apps/desktop/scripts/lab.sh; ready 'http://127.0.0.1:41717/active?f=native' >/dev/null ;;
  app) app ;;
  backend) backend ;;
  e2e) shift; e2e "$@" ;;
  *) sed -n '2,8p' "$0"; exit 1 ;;
esac
