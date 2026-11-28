#!/bin/bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Galion Labs
# Put the previous live start script back and start it on 127.0.0.1:7881.
# Does not touch any other port. Does not listen until it starts that script.
#
# Usage: scripts/laptop/rollback.sh [--backup FILE]
#
# Exit codes:
#   0  the backup is restored, and /health on 127.0.0.1:7881 is ok
#      (or there was no previous script, and 7881 is no longer listening)
#   1  no backup, the copy failed, or /health failed after the restore
#   2  bad arguments
#   3  7881 is held by something that is not samantha-local. Nothing was changed.

set -euo pipefail
export LC_ALL=C

HERE=$(CDPATH='' cd -- "$(dirname "$0")" && pwd)
# shellcheck source-path=SCRIPTDIR
# shellcheck source=common.sh
source "$HERE/common.sh"
# Read by common.sh.
# shellcheck disable=SC2034
LOG_PREFIX=rollback

PORT=7881
BACKUP=

usage() {
  cat <<'EOF'
usage: rollback.sh [--backup FILE]

Restores start-samantha-linux.sh under /home/galion/galion-deploy and starts
it on 127.0.0.1:7881. With no --backup, the newest
start-samantha-linux.sh.*.bak in that directory is used.

Exit 0: health ok, or there was no previous script and 7881 is stopped.
Exit 1: no backup, or health failed after the restore.
Exit 2: bad arguments.
Exit 3: 7881 is not samantha-local. Nothing was changed.
EOF
}

while [ $# -gt 0 ]; do
  case "$1" in
    --backup)
      [ $# -ge 2 ] || die 2 "--backup needs a file"
      BACKUP=$2
      shift 2
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      die 2 "unknown argument $1"
      ;;
  esac
done

if [ -z "$BACKUP" ]; then
  BACKUP=$(find "$DEPLOY_ROOT" -maxdepth 1 -type f -name 'start-samantha-linux.sh.*.bak' -printf '%T@ %p\n' 2>/dev/null \
    | sort -nr \
    | head -n 1 \
    | cut -d' ' -f2-)
fi
if [ -z "$BACKUP" ] || [ ! -f "$BACKUP" ]; then
  die 1 "no start-samantha-linux.sh backup under $DEPLOY_ROOT"
fi

set +e
stop_samantha "$PORT"
status=$?
set -e
if [ "$status" -eq 3 ]; then
  exit 3
fi
if [ "$status" -ne 0 ]; then
  die 1 "could not stop samantha-local on 127.0.0.1:$PORT"
fi

mkdir -p "$DEPLOY_ROOT"
cp -- "$BACKUP" "$CANONICAL_START"
chmod 700 "$CANONICAL_START"
log "restored $CANONICAL_START from $BACKUP"

if grep -q '^# galion-deploy: no previous start script$' "$CANONICAL_START"; then
  log "no previous start script. 7881 is stopped."
  exit 0
fi

pidfile=$DEPLOY_ROOT/rollback.pid
log=$DEPLOY_ROOT/rollback.log
nohup "$CANONICAL_START" >>"$log" 2>&1 &
printf '%s\n' "$!" >"$pidfile"
log "started pid $(cat "$pidfile")"

if ! wait_health "$PORT" "$pidfile"; then
  tail_log "$log"
  die 1 "restored script did not become healthy"
fi
exit 0
