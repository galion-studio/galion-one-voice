# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Galion Labs
# Shared helpers for the laptop deploy scripts. Sourcing this file starts nothing.

# shellcheck shell=bash

LOG_PREFIX=${LOG_PREFIX:-laptop}
DEPLOY_ROOT=/home/galion/galion-deploy
# Used by deploy.sh and rollback.sh.
# shellcheck disable=SC2034
CANONICAL_START="$DEPLOY_ROOT/start-samantha-linux.sh"

log() {
  printf '%s: %s\n' "$LOG_PREFIX" "$*" >&2
}

die() {
  local code=$1
  shift
  log "$*"
  exit "$code"
}

# Print the pid listening on 127.0.0.1:PORT, or nothing.
# Exit 0 when the port is free or held by one process.
# Exit 3 when more than one process listens there.
listener_pid() {
  local port=$1
  local hex inodes inode pids pid fd target nullglob_was=0
  if shopt -q nullglob; then
    nullglob_was=1
  fi
  hex=$(printf '%04X' "$port")
  inodes=$(awk -v hex="$hex" '
    NR > 1 {
      split($2, a, ":")
      if (toupper(a[1]) == "0100007F" && toupper(a[2]) == hex && $4 == "0A")
        print $10
    }
  ' /proc/net/tcp)
  pids=
  shopt -s nullglob
  for inode in $inodes; do
    if [ -z "$inode" ] || [ "$inode" = "0" ]; then
      continue
    fi
    for fd in /proc/[0-9]*/fd/*; do
      target=$(readlink "$fd" 2>/dev/null || true)
      if [ "$target" = "socket:[$inode]" ]; then
        pid=${fd#/proc/}
        pid=${pid%%/*}
        case " $pids " in
          *" $pid "*) ;;
          *) pids="${pids:+$pids }$pid" ;;
        esac
      fi
    done
  done
  if [ "$nullglob_was" -eq 0 ]; then
    shopt -u nullglob
  fi
  case "$pids" in
    ''|*[!0-9\ ]*)
      printf '\n'
      return 0
      ;;
    *' '*)
      log "127.0.0.1:$port has more than one listener ($pids)"
      return 3
      ;;
  esac
  printf '%s\n' "$pids"
}

is_samantha() {
  local pid=$1
  local cmd
  [ -r "/proc/$pid/cmdline" ] || return 1
  cmd=$(tr '\0' ' ' <"/proc/$pid/cmdline")
  case "$cmd" in
    *samantha-local*|*start-samantha-linux*) return 0 ;;
  esac
  return 1
}

# Stop the samantha-local listener on 127.0.0.1:PORT.
# Exit 0 when the port is free afterwards.
# Exit 3 when the listener is some other program. It is left running.
stop_samantha() {
  local port=$1
  local pid
  if ! pid=$(listener_pid "$port"); then
    return 3
  fi
  if [ -z "$pid" ]; then
    return 0
  fi
  if ! is_samantha "$pid"; then
    log "127.0.0.1:$port is pid $pid and it is not samantha-local. Not signalling it."
    return 3
  fi
  log "stopping samantha-local pid $pid on 127.0.0.1:$port"
  kill -TERM "$pid" 2>/dev/null || true
  local n=0
  while [ "$n" -lt 5 ]; do
    n=$((n + 1))
    if ! kill -0 "$pid" 2>/dev/null; then
      return 0
    fi
    sleep 1
  done
  kill -KILL "$pid" 2>/dev/null || true
  sleep 1
  if kill -0 "$pid" 2>/dev/null; then
    log "pid $pid did not exit"
    return 1
  fi
  return 0
}

# Exit 0 when GET /health is ok, duplex, and bound to 127.0.0.1:PORT.
# $2 is a pid file. If that pid dies, return 1.
wait_health() {
  local port=$1
  local pidfile=${2:-}
  local n=0 body pid
  while [ "$n" -lt 90 ]; do
    n=$((n + 1))
    if [ -n "$pidfile" ] && [ -f "$pidfile" ]; then
      pid=$(tr -cd '0-9' <"$pidfile" || true)
      if [ -n "$pid" ] && ! kill -0 "$pid" 2>/dev/null; then
        log "process $pid exited before /health"
        return 1
      fi
    fi
    body=$(curl --silent --show-error --max-time 2 "http://127.0.0.1:${port}/health" || true)
    if printf '%s' "$body" | grep -q '"ok":true' \
      && printf '%s' "$body" | grep -q '"duplex":true' \
      && printf '%s' "$body" | grep -Fq "\"bind\":\"127.0.0.1:${port}\""; then
      log "health ok on 127.0.0.1:$port"
      return 0
    fi
    sleep 1
  done
  log "/health on 127.0.0.1:$port was not ready within 90 seconds"
  return 1
}

tail_log() {
  local file=$1
  if [ -f "$file" ]; then
    log "last lines of $file"
    tail -n 40 "$file" >&2 || true
  fi
}
