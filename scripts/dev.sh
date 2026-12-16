#!/usr/bin/env bash
#
# dev.sh — the dev environment in a tmux session (`inmargin-dev`), one window per service.
#
#   scripts/dev.sh up [service...]        create missing windows and start them (running ones are left alone)
#   scripts/dev.sh restart [service...]   kill and start again
#   scripts/dev.sh stop [service...]      stop the process but keep the window (pause)
#   scripts/dev.sh start [service...]     start a stopped window again
#   scripts/dev.sh down [service...]      close the windows (no service: the whole session)
#   scripts/dev.sh status                 what runs, on which port, and the link
#   scripts/dev.sh logs <service> [-f|-n N]  the service log (in /tmp/inmargin-dev/<service>.log)
#   scripts/dev.sh errors                 recent error lines of every service
#   scripts/dev.sh attach                 attach to the session
#
# No service means all of them. Services: auth api worker mcp web site (the landing page; web: https, a self-signed certificate in apps/web/.cert).
# `up` first starts Postgres and Redis (compose.yaml, ports 41720/41721) and applies pending migrations.
# Env: .env.development (committed defaults), then .env, then .env.local (yours, gitignored); what the caller's shell
# already has wins (direnv's keys, LLM_PROVIDER=fake scripts/dev.sh restart api worker → offline answers).
# DEV_HOST (in .env.local; default localhost) is the address other machines (the Mac) reach this one at; AUTH_URL/API_URL use it.
set -euo pipefail

SESSION=inmargin-dev
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
LOGS=/tmp/inmargin-dev
# Each run loads the folder's .envrc afresh (direnv exec), so a started or restarted service gets the current keys,
# not whatever the shell or the tmux server had when it began. The values are then written into the window's command.
if [ "${INMARGIN_DEV_ENV:-}" != 1 ] && command -v direnv >/dev/null && [ -f "$ROOT/.envrc" ]; then
  INMARGIN_DEV_ENV=1 DIRENV_LOG_FORMAT= exec direnv exec "$ROOT" "$0" "$@"
fi
# A value from the env files, the last one that sets it.
from_files() { { cat "$ROOT/.env.development" "$ROOT/.env" "$ROOT/.env.local" 2>/dev/null || true; } | sed -n "s/^$1=//p" | tail -1; }
HOST=${DEV_HOST:-$(from_files DEV_HOST)}
HOST=${HOST:-localhost}

SERVICES=(auth api worker mcp web site)

command_for() {
  case "$1" in
    auth) echo "bun --watch apps/auth/src/index.ts" ;;
    api) echo "bun --watch apps/api/src/index.ts" ;;
    worker) echo "bun --watch apps/worker/src/index.ts" ;;
    mcp) echo "bun --watch apps/mcp/src/index.ts" ;;
    web) echo "cd apps/web && bunx vite" ;;
    site) echo "cd apps/site && bunx vite" ;;
    *) echo "unknown service: $1 (use: ${SERVICES[*]})" >&2; exit 1 ;;
  esac
}

port_for() {
  case "$1" in
    auth) echo 41710 ;; api) echo 41711 ;; mcp) echo 41714 ;; web) echo 41712 ;; site) echo 41715 ;; *) echo "" ;;
  esac
}

VARS=(DATABASE_URL AUTH_DATABASE_URL REDIS_URL BETTER_AUTH_SECRET AUTH_URL API_URL MCP_URL WEB_ORIGINS LLM_PROVIDER LLM_BASE_URL LLM_API_KEY LLM_MODEL LLM_REASONING PROMPTS_DIR DEFAULT_NATIVE_LANGUAGE CHECK_DAILY_LIMIT QUOTA_EXEMPT SIGNUP_ALLOWLIST)
# What the caller set (LLM_PROVIDER=fake scripts/dev.sh …) wins over the files.
declare -A CALLER=()
for v in "${VARS[@]}"; do [ -n "${!v-}" ] && CALLER[$v]=${!v}; done

load_env() {
  set -a
  # shellcheck disable=SC1091
  local f
  for f in .env.development .env .env.local; do [ -f "$ROOT/$f" ] && . "$ROOT/$f"; done
  AUTH_URL=${DEV_AUTH_URL:-http://$HOST:41710}
  API_URL=${DEV_API_URL:-http://$HOST:41711}
  MCP_URL=${DEV_MCP_URL:-http://$HOST:41714}
  for v in "${!CALLER[@]}"; do printf -v "$v" '%s' "${CALLER[$v]}"; done
  set +a
}

window() { echo "$SESSION:$1"; }
has_session() { tmux has-session -t "$SESSION" 2>/dev/null; }
has_window() { has_session && tmux list-windows -t "$SESSION" -F '#W' | grep -qx "$1"; }

# The env is exported into the window's command line (tmux doesn't inherit it once the server runs).
envline() {
  load_env
  local v out=""
  for v in "${VARS[@]}"; do
    out+="export $v=$(printf '%q' "${!v-}"); "
  done
  echo "$out"
}

# When the process exits, the window stays open in a shell.
line() { echo "$(envline) $(command_for "$1"); echo; echo '■ $1 exited — scripts/dev.sh start $1'; exec \$SHELL"; }

start_service() {
  local s=$1
  mkdir -p "$LOGS"
  : >"$LOGS/$s.log"
  if ! has_session; then
    tmux new-session -d -s "$SESSION" -n "$s" -c "$ROOT" "$(line "$s")"
  elif has_window "$s"; then
    tmux respawn-window -k -t "$(window "$s")" -c "$ROOT" "$(line "$s")"
  else
    tmux new-window -d -t "$SESSION" -n "$s" -c "$ROOT" "$(line "$s")"
  fi
  tmux pipe-pane -t "$(window "$s")" "cat >> $LOGS/$s.log"
  echo "▶ $s"
}

stop_service() {
  local s=$1
  has_window "$s" || { echo "· $s has no window"; return; }
  tmux respawn-window -k -t "$(window "$s")" -c "$ROOT" "echo '⏸ $s stopped — scripts/dev.sh start $s'; exec \$SHELL"
  echo "⏸ $s"
}

running() { # window exists and its shell has children (stopped = only the idle shell)
  has_window "$1" || return 1
  local pid
  pid=$(tmux display-message -p -t "$(window "$1")" '#{pane_pid}')
  pgrep -P "$pid" >/dev/null
}

infra() {
  (cd "$ROOT" && docker compose up -d --wait postgres redis >/dev/null 2>&1) && echo "▶ postgres, redis (compose)"
  load_env
  (cd "$ROOT" && bun run db:migrate >/dev/null 2>&1) && echo "▶ migrations applied"
}

targets() { if (($#)); then for s in "$@"; do command_for "$s" >/dev/null; echo "$s"; done; else printf '%s\n' "${SERVICES[@]}"; fi; }

action=${1:-status}
shift || true

case "$action" in
  up)
    (($#)) || infra
    for s in $(targets "$@"); do if running "$s"; then echo "· $s is already running"; else start_service "$s"; fi; done ;;
  restart | start)
    for s in $(targets "$@"); do start_service "$s"; done ;;
  stop)
    for s in $(targets "$@"); do stop_service "$s"; done ;;
  down)
    if (($#)); then
      for s in $(targets "$@"); do has_window "$s" && tmux kill-window -t "$(window "$s")" && echo "✕ $s"; done
    else
      has_session && tmux kill-session -t "$SESSION" && echo "✕ session $SESSION"
    fi ;;
  status)
    printf '%-10s %-9s %-6s %s\n' service state port link
    for s in "${SERVICES[@]}"; do
      p=$(port_for "$s")
      if running "$s"; then state=running; elif has_window "$s"; then state=stopped; else state=—; fi
      listening=""
      scheme=http; [[ "$s" == web ]] && scheme=https
      [[ -n "$p" ]] && ss -ltn "sport = :$p" | grep -q LISTEN && listening="$scheme://$HOST:$p"
      [[ -n "$p" && -z "$listening" && "$state" == running ]] && listening="(starting…)"
      printf '%-10s %-9s %-6s %s\n' "$s" "$state" "${p:-—}" "$listening"
    done
    for c in postgres:41720 redis:41721; do
      ss -ltn "sport = :${c#*:}" | grep -q LISTEN && st=listening || st="down (scripts/dev.sh up)"
      printf '%-10s %-9s %-6s\n' "${c%%:*}" "$st" "${c#*:}"
    done ;;
  logs)
    s=${1:?usage: scripts/dev.sh logs <service> [-f|-n N]}
    command_for "$s" >/dev/null
    case "${2:-}" in
      -f) tail -f "$LOGS/$s.log" ;;
      -n) tail -n "${3:-60}" "$LOGS/$s.log" ;;
      *) tail -n 60 "$LOGS/$s.log" ;;
    esac ;;
  errors)
    for s in "${SERVICES[@]}"; do
      [ -f "$LOGS/$s.log" ] || continue
      out=$(grep -n -i -E "error|exception|failed|✗" "$LOGS/$s.log" | tail -n 15 || true)
      [ -n "$out" ] && { echo "── $s"; echo "$out"; }
    done; true ;;
  attach)
    exec tmux attach -t "$SESSION" ;;
  *)
    sed -n '3,19p' "$0"; exit 1 ;;
esac
