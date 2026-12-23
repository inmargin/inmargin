#!/usr/bin/env bash
# The Mac test host (MAC=user@host, see CLAUDE.local.md): sync the desktop app, build it, run the lab, tunnel the
# test doors here.
#   scripts/mac.sh sync      copy apps/desktop to ~/inmargin/apps/desktop on the Mac
#   scripts/mac.sh build     sync + scripts/dev-build.sh there (signs and installs "inmargin Dev")
#   scripts/mac.sh lab       sync + build and open the lab app
#   scripts/mac.sh tunnel    forward the app's (41718) and the lab's (41717) doors to this machine, in the background
#   scripts/mac.sh logs      the dev app's stderr (the last 80 lines)
#   scripts/mac.sh e2e       tunnel + bun scripts/e2e.ts (backend must be up: scripts/dev.sh up)
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
from_files() { { cat "$ROOT/.env.development" "$ROOT/.env" "$ROOT/.env.local" 2>/dev/null || true; } | sed -n "s/^$1=//p" | tail -1; }
[ -z "${MAC:-}" ] && MAC=$(from_files MAC)
: "${MAC:?set MAC=user@host (the Mac test host) in .env.local}"
HOST=${DEV_HOST:-$(from_files DEV_HOST)}
: "${HOST:?set DEV_HOST in .env.local: the address the Mac reaches this machine at}"

sync() { rsync -az --delete --exclude target --exclude node_modules --exclude /src-tauri/gen "$ROOT/apps/desktop/" "$MAC:inmargin/apps/desktop/"; }
tunnel() {
  curl -s -m 2 http://127.0.0.1:41718/state >/dev/null || ssh -fN -o ExitOnForwardFailure=yes -L 41718:127.0.0.1:41718 -L 41717:127.0.0.1:41717 "$MAC"
  echo "▶ tunnel: 127.0.0.1:41718 (app), 127.0.0.1:41717 (lab)"
}

case "${1:-}" in
  sync) sync ;;
  build) sync; ssh "$MAC" "cd ~/inmargin/apps/desktop && INMARGIN_API_URL=http://$HOST:41711 INMARGIN_AUTH_URL=http://$HOST:41710 scripts/dev-build.sh" ;;
  lab) sync; ssh "$MAC" "cd ~/inmargin/apps/desktop && scripts/lab.sh" ;;
  tunnel) tunnel ;;
  logs) ssh "$MAC" 'log show --last 5m --predicate "process == \"inmargin Dev\"" --style compact 2>/dev/null | tail -80' ;;
  e2e) tunnel; shift; cd "$ROOT" && LAB_FIELDS="${LAB_FIELDS:-native textarea editable chrome-editable chrome-textarea chrome-prompt chrome-slack}" bun scripts/e2e.ts "$@" ;;
  *) sed -n '2,10p' "$0"; exit 1 ;;
esac
