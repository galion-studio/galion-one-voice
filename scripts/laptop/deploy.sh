#!/bin/bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Galion Labs
# Hand deploy of samantha-local onto the laptop.
# Builds one commit, installs it under /home/galion/galion-deploy, starts it
# on 127.0.0.1 only, waits for /health, and posts five typed lines.
# Nothing listens until this script is run. It never binds a public address.
# It does not read or write the knowledge cards. It only passes the directory
# path through. It does not touch 7881 unless --live is passed.
#
# Usage:
#   scripts/laptop/deploy.sh [--commit REV] [--port N]
#   scripts/laptop/deploy.sh --live [--commit REV]
#
# Defaults: commit origin/main, port 7882.
# --live is port 7881. It backs up start-samantha-linux.sh, swaps it, and
# rolls back if /health or the smoke fails.
#
# Exit codes:
#   0  /health is ok and the five /v2/say lines passed
#   1  build, start, health, or smoke failed. With --live, the previous
#      start script was restored when a backup existed and rollback succeeded.
#   2  refused: 7881 without --live, --live with another port, or bad arguments
#   3  that port is held by something that is not samantha-local. No swap.
#   4  --live rollback itself failed

set -euo pipefail
export LC_ALL=C

HERE=$(CDPATH='' cd -- "$(dirname "$0")" && pwd)
REPO=$(CDPATH='' cd -- "$HERE/../.." && pwd)
# shellcheck source-path=SCRIPTDIR
# shellcheck source=common.sh
source "$HERE/common.sh"
# Read by common.sh.
# shellcheck disable=SC2034
LOG_PREFIX=deploy

LIVE=0
PORT=7882
PORT_SET=0
REV=origin/main
SWAPPED=0
BACKUP=
CREATED=0
STARTED=0

usage() {
  cat <<'EOF'
usage: deploy.sh [--commit REV] [--port N]
       deploy.sh --live [--commit REV]

Default commit is origin/main. Default port is 7882.
7881 is refused unless --live is passed. --live swaps only 7881.

The binary is release, --features piper, installed at
/home/galion/galion-deploy/linux-<port>-<shortsha>.
GALION_HORBM_KNOWLEDGE from the shell wins. Otherwise the value is copied
from the current start-samantha-linux.sh. The knowledge directory is not
modified.

Exit 0: health ok and the five say lines passed.
Exit 1: build, start, health, or smoke failed (live rolls back).
Exit 2: refused port or bad arguments.
Exit 3: the port is not samantha-local. Nothing was swapped.
Exit 4: live rollback failed.
EOF
}

# Invoked by the EXIT trap. Shellcheck does not see that call.
# shellcheck disable=SC2317
on_exit() {
  local status=$?
  trap - EXIT
  if [ "$status" -ne 0 ] && [ "$SWAPPED" -eq 1 ]; then
    log "health or smoke failed; rolling back"
    if "$HERE/rollback.sh" --backup "$BACKUP"; then
      status=1
    else
      status=4
    fi
  fi
  # A failed install that never swapped and never started should not block the next try.
  if [ "$status" -ne 0 ] && [ "$SWAPPED" -eq 0 ] && [ "$STARTED" -eq 0 ] && [ "$CREATED" -eq 1 ]; then
    case "$DEST" in
      "$DEPLOY_ROOT"/linux-*) rm -rf "$DEST" ;;
    esac
  fi
  exit "$status"
}
trap 'on_exit' EXIT

while [ $# -gt 0 ]; do
  case "$1" in
    --live)
      LIVE=1
      shift
      ;;
    --port)
      [ $# -ge 2 ] || die 2 "--port needs a number"
      PORT=$2
      PORT_SET=1
      shift 2
      ;;
    --commit)
      [ $# -ge 2 ] || die 2 "--commit needs a revision"
      REV=$2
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

case "$PORT" in
  ''|*[!0-9]*) die 2 "port must be a number" ;;
esac
if [ "$PORT" -lt 1 ] || [ "$PORT" -gt 65535 ]; then
  die 2 "port must be 1-65535"
fi
if [ "$LIVE" -eq 1 ]; then
  if [ "$PORT_SET" -eq 0 ]; then
    PORT=7881
  elif [ "$PORT" != 7881 ]; then
    die 2 "--live swaps 7881 only"
  fi
elif [ "$PORT" = 7881 ]; then
  die 2 "refusing 7881 without --live. The test port is 7882."
fi

command -v curl >/dev/null 2>&1 || die 1 "curl is not installed"
command -v python3 >/dev/null 2>&1 || die 1 "python3 is not installed"
command -v git >/dev/null 2>&1 || die 1 "git is not installed"

pick_rustc() {
  local homes=() home tool
  if [ -n "${RUSTUP_HOME:-}" ]; then
    homes+=("$RUSTUP_HOME")
  fi
  homes+=("/opt/galion/rustup" "/mnt/g/galion/ci/toolchains/rustup")
  for home in "${homes[@]}"; do
    tool="$home/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin"
    if [ -x "$tool/cargo" ] && [ -x "$tool/rustc" ]; then
      export RUSTUP_HOME="$home"
      export PATH="$tool:$PATH"
      return 0
    fi
  done
  if command -v rustc >/dev/null 2>&1; then
    case "$(rustc --version)" in
      'rustc 1.100.1 '*) return 0 ;;
    esac
  fi
  return 1
}

if ! pick_rustc; then
  die 1 "rustc 1.100.1 not found. Install with RUSTUP_HOME=/opt/galion/rustup rustup toolchain install 1.100.1 --profile minimal"
fi
log "rustc $(rustc --version)"

if [ ! -f "$REPO/voice-stack/Cargo.toml" ]; then
  die 1 "voice-stack/Cargo.toml is not in $REPO"
fi

if [[ "$REV" == origin/* ]]; then
  branch=${REV#origin/}
  if ! git -C "$REPO" fetch origin "$branch"; then
    log "git fetch origin $branch failed; using the local ref"
  fi
fi
SHA=$(git -C "$REPO" rev-parse --verify "${REV}^{commit}") || die 1 "unknown commit $REV"
SHORT=$(git -C "$REPO" rev-parse --short=12 "$SHA")
log "commit $SHORT ($REV)"

if ! pid=$(listener_pid "$PORT"); then
  exit 3
fi
if [ -n "$pid" ]; then
  if ! is_samantha "$pid"; then
    log "127.0.0.1:$PORT is pid $pid and it is not samantha-local. Not signalling it."
    exit 3
  fi
  if [ "$LIVE" -eq 0 ]; then
    die 1 "127.0.0.1:$PORT is already samantha-local pid $pid. Stop it before a test deploy."
  fi
fi

mkdir -p "$DEPLOY_ROOT/src"
SRC="$DEPLOY_ROOT/src/$SHA"
if [ ! -f "$SRC/.archive-ok" ] || [ "$(cat "$SRC/.archive-ok")" != "$SHA" ]; then
  rm -rf "$SRC"
  mkdir -p "$SRC"
  if ! git -C "$REPO" archive "$SHA" | tar -x -C "$SRC"; then
    rm -rf "$SRC"
    die 1 "git archive of $SHA failed"
  fi
  printf '%s\n' "$SHA" >"$SRC/.archive-ok"
fi

export CARGO_TARGET_DIR="$DEPLOY_ROOT/target"
log "cargo build --release --locked --features piper"
if ! cargo build --release --locked \
  --manifest-path "$SRC/voice-stack/Cargo.toml" \
  -p samantha-local-server \
  --features piper; then
  die 1 "cargo build failed"
fi
BIN="$CARGO_TARGET_DIR/release/samantha-local"
[ -x "$BIN" ] || die 1 "binary missing at $BIN"

DEST="$DEPLOY_ROOT/linux-${PORT}-${SHORT}"
if [ -e "$DEST" ]; then
  die 1 "$DEST already exists"
fi
mkdir -p "$DEST"
CREATED=1
cp -a "$BIN" "$DEST/samantha-local"
chmod 755 "$DEST/samantha-local"
cp -a "$SRC/voice-stack/local-server/ui" "$DEST/ui"
printf '%s\n' "$SHA" >"$DEST/REV"
printf '%s\n' "$PORT" >"$DEST/PORT"

# Settings copied from a hand-made start script. Knowledge from the shell wins.
declare -A SETTINGS=()
ORDER=()

drop_key() {
  case "$1" in
    GALION_VOICE_WS|GALION_SAMANTHA_WS|GALION_VOICE_UI|GALION_SAMANTHA_UI) return 0 ;;
  esac
  return 1
}

remember() {
  local key=$1 value=$2
  drop_key "$key" && return 0
  case "$key" in
    [A-Za-z_]*) ;;
    *) return 0 ;;
  esac
  case "$key" in
    *[!A-Za-z0-9_]*) return 0 ;;
  esac
  if [[ "$value" == *'$'* || "$value" == *'`'* ]]; then
    log "skipping $key because the value is not a literal"
    return 0
  fi
  if [ -z "${SETTINGS[$key]+x}" ]; then
    ORDER+=("$key")
  fi
  SETTINGS[$key]=$value
}

unquote() {
  local v=$1 n=${#1} first last
  if [ "$n" -ge 2 ]; then
    first=${v:0:1}
    last=${v:n-1:1}
    if [ "$first" = '"' ] && [ "$last" = '"' ]; then
      v=${v:1:n-2}
      v=${v//\\\"/\"}
      v=${v//\\\\/\\}
    elif [ "$first" = "'" ] && [ "$last" = "'" ]; then
      v=${v:1:n-2}
    fi
  fi
  printf '%s' "$v"
}

read_start_file() {
  local file=$1 line key value
  [ -f "$file" ] || return 0
  log "reading settings from $file"
  while IFS= read -r line || [ -n "$line" ]; do
    line=${line%$'\r'}
    line=${line#"${line%%[![:space:]]*}"}
    case "$line" in
      ''|'#'*) continue ;;
    esac
    case "$line" in
      export\ *) line=${line#export } ;;
    esac
    line=${line%"${line##*[![:space:]]}"}
    case "$line" in
      [A-Za-z_]*=*) ;;
      *) continue ;;
    esac
    key=${line%%=*}
    value=$(unquote "${line#*=}")
    remember "$key" "$value"
  done <"$file"
}

FOUND_START=
for candidate in \
  "$CANONICAL_START" \
  /home/galion/start-samantha-linux.sh \
  /mnt/g/galion/work/start-samantha-linux.sh \
  "$REPO/start-samantha-linux.sh"
do
  if [ -f "$candidate" ]; then
    FOUND_START=$candidate
    break
  fi
done
if [ -n "$FOUND_START" ]; then
  read_start_file "$FOUND_START"
fi

if [ -n "${GALION_HORBM_KNOWLEDGE:-}" ]; then
  remember GALION_HORBM_KNOWLEDGE "$GALION_HORBM_KNOWLEDGE"
  log "GALION_HORBM_KNOWLEDGE from the shell"
elif [ -n "${SETTINGS[GALION_HORBM_KNOWLEDGE]:-}" ]; then
  log "GALION_HORBM_KNOWLEDGE from the start script"
else
  die 1 "set GALION_HORBM_KNOWLEDGE, or put it in start-samantha-linux.sh"
fi
if [ ! -d "${SETTINGS[GALION_HORBM_KNOWLEDGE]}" ]; then
  die 1 "GALION_HORBM_KNOWLEDGE is not a directory: ${SETTINGS[GALION_HORBM_KNOWLEDGE]}"
fi

if [ -z "${SETTINGS[HORBM_DATA]:-}" ]; then
  if [ -d /mnt/g/galion/work/horbm-poc/data ]; then
    remember HORBM_DATA /mnt/g/galion/work/horbm-poc/data
  elif [ -d "$REPO/horbm-poc/data" ]; then
    remember HORBM_DATA "$REPO/horbm-poc/data"
  else
    log "HORBM_DATA is unset and horbm-poc/data was not found. The mouth may have no voice file."
  fi
fi

# First deploy, with no start script: keep a few voice paths the shell already has.
if [ -z "$FOUND_START" ]; then
  for key in \
    GALION_VOSK_MODEL GALION_VOSK_LIB GALION_PREFIX_INDEX \
    GALION_DUPLEX_MOUTH GALION_EOT_SILENCE_MS GALION_BACKCHANNEL \
    GALION_PIPER_MODEL GALION_PIPER_CONFIG GALION_A21_MODEL GALION_A21_RUNTIME \
    GALION_CPU LD_LIBRARY_PATH OMP_NUM_THREADS OMP_WAIT_POLICY
  do
    if [ -n "${!key:-}" ]; then
      remember "$key" "${!key}"
    fi
  done
fi

INSTANCE="$DEST/start-samantha-linux.sh"
{
  printf '%s\n' '#!/bin/bash'
  printf '%s\n' '# SPDX-License-Identifier: MIT'
  printf '%s\n' '# Copyright (c) 2026 Galion Labs'
  printf '%s\n' '# Generated by scripts/laptop/deploy.sh. Do not commit.'
  printf '%s\n' "set -eu"
  for key in "${ORDER[@]}"; do
    printf 'export %s=%q\n' "$key" "${SETTINGS[$key]}"
  done
  printf '%s\n' 'unset GALION_SAMANTHA_WS'
  printf 'export GALION_VOICE_WS=%q\n' "127.0.0.1:${PORT}"
  printf 'export GALION_VOICE_UI=%q\n' "$DEST/ui"
  printf 'cd %q\n' "$DEST"
  printf 'exec %q --port %q --ui %q\n' "$DEST/samantha-local" "$PORT" "$DEST/ui"
} >"$INSTANCE"
chmod 700 "$INSTANCE"

if [ "$LIVE" -eq 1 ]; then
  mkdir -p "$DEPLOY_ROOT"
  stamp=$(date -u +%Y%m%dT%H%M%SZ)
  BACKUP="$DEPLOY_ROOT/start-samantha-linux.sh.${stamp}.bak"
  if [ -f "$CANONICAL_START" ]; then
    cp -- "$CANONICAL_START" "$BACKUP"
  else
    {
      printf '%s\n' '#!/bin/bash'
      printf '%s\n' '# galion-deploy: no previous start script'
      printf '%s\n' 'echo "no previous start-samantha-linux.sh" >&2'
      printf '%s\n' 'exit 1'
    } >"$BACKUP"
    chmod 700 "$BACKUP"
  fi
  {
    printf '%s\n' '#!/bin/bash'
    printf '%s\n' '# SPDX-License-Identifier: MIT'
    printf '%s\n' '# Copyright (c) 2026 Galion Labs'
    printf '%s\n' "# Live pointer. Commit $SHORT port $PORT."
    printf '%s\n' 'set -eu'
    printf 'exec %q\n' "$INSTANCE"
  } >"$CANONICAL_START"
  chmod 700 "$CANONICAL_START"
  SWAPPED=1
  log "backed up the previous start script to $BACKUP"
  set +e
  stop_samantha "$PORT"
  status=$?
  set -e
  if [ "$status" -eq 3 ]; then
    exit 3
  fi
  if [ "$status" -ne 0 ]; then
    die 1 "could not stop the previous listener on 127.0.0.1:$PORT"
  fi
  START_SCRIPT=$CANONICAL_START
else
  START_SCRIPT=$INSTANCE
fi

PIDFILE=$DEST/samantha.pid
LOG=$DEST/samantha.log
nohup "$START_SCRIPT" >>"$LOG" 2>&1 &
printf '%s\n' "$!" >"$PIDFILE"
STARTED=1
log "started pid $(cat "$PIDFILE") on 127.0.0.1:$PORT"
log "log $LOG"

if ! wait_health "$PORT" "$PIDFILE"; then
  tail_log "$LOG"
  if [ "$LIVE" -eq 0 ]; then
    stop_samantha "$PORT" || true
  fi
  die 1 "health failed"
fi

say_line() {
  local text=$1 expect=$2 mode=$3
  local payload code reply tmp
  payload=$(python3 -c 'import json,sys; print(json.dumps({"text": sys.argv[1]}))' "$text")
  tmp=$(mktemp)
  if ! code=$(curl --silent --show-error --max-time 30 \
    -H 'Content-Type: application/json' \
    --data "$payload" \
    -o "$tmp" \
    -w '%{http_code}' \
    "http://127.0.0.1:${PORT}/v2/say"); then
    rm -f "$tmp"
    log "smoke: curl failed for [$text]"
    return 1
  fi
  reply=$(python3 -c 'import json,sys; print(json.load(sys.stdin).get("reply",""))' <"$tmp")
  rm -f "$tmp"
  if [ "$code" != 200 ]; then
    log "smoke fail [$text] http $code reply [$reply]"
    return 1
  fi
  if [ "$mode" = nonempty ] && [ -z "$reply" ]; then
    log "smoke fail [$text] empty reply"
    return 1
  fi
  if [ "$mode" = exact ] && [ "$reply" != "$expect" ]; then
    log "smoke fail [$text] got [$reply] want [$expect]"
    return 1
  fi
  log "say [$text] -> $reply"
}

smoke_ok=0
if say_line "hello" "" nonempty \
  && say_line "how are you" "I'm here." exact \
  && say_line "what's your name" "I'm Galion." exact \
  && say_line "thanks" "I'm here." exact \
  && say_line "what is a kettle" "I don't know." exact; then
  smoke_ok=1
fi
if [ "$smoke_ok" -ne 1 ]; then
  tail_log "$LOG"
  if [ "$LIVE" -eq 0 ]; then
    stop_samantha "$PORT" || true
  fi
  die 1 "smoke failed"
fi

log "smoke passed on 127.0.0.1:$PORT"
log "open http://127.0.0.1:${PORT}/"
if [ "$LIVE" -eq 0 ]; then
  log "7881 was not touched"
fi
exit 0
