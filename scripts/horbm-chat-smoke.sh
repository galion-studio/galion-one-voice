#!/bin/sh
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Galion Labs
# Laptop smoke for HORBM text chat. Loopback only. Refuses port 7881.
# Does not touch a live 7881 process. Does not commit dialogue files.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
PORT="${GALION_HORBM_CHAT_PORT:-7884}"
if [ "$PORT" = "7881" ]; then
  echo "horbm-chat-smoke: refuses port 7881" >&2
  exit 1
fi

can_write() {
  dir=$1
  mkdir -p "$dir" 2>/dev/null || return 1
  probe="$dir/.galion-write-probe.$$"
  if (echo ok > "$probe") 2>/dev/null; then
    rm -f "$probe"
    return 0
  fi
  return 1
}

pick_dir() {
  current=$1
  shift
  if [ -n "$current" ] && can_write "$current"; then
    printf '%s\n' "$current"
    return 0
  fi
  for candidate in "$@"; do
    if can_write "$candidate"; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done
  return 1
}

TMPDIR=$(pick_dir "${TMPDIR:-}" /var/cache/galion/tmp /mnt/g/galion/tmp /mnt/g/galion/work/tmp "${HOME}/.cache/galion/tmp" /tmp)
export TMPDIR TMP="$TMPDIR" TEMP="$TMPDIR"
CARGO_HOME=$(pick_dir "${CARGO_HOME:-}" /opt/galion/cargo /mnt/g/galion/ci/toolchains/cargo "${HOME}/.cargo")
export CARGO_HOME
if [ -z "${CARGO_TARGET_DIR:-}" ]; then
  if can_write /mnt/g/galion/work/target-voice; then
    CARGO_TARGET_DIR=/mnt/g/galion/work/target-voice
  else
    CARGO_TARGET_DIR="$ROOT/voice-stack/target"
  fi
  export CARGO_TARGET_DIR
fi

if [ -z "${GALION_HORBM_KNOWLEDGE:-}" ] && [ -d /mnt/g/galion/horbm/knowledge ]; then
  export GALION_HORBM_KNOWLEDGE=/mnt/g/galion/horbm/knowledge
fi
if [ -z "${GALION_PREFIX_INDEX:-}" ] && [ -f /mnt/g/galion/work/horbm-prefix/index/prefix.fst ]; then
  export GALION_PREFIX_INDEX=/mnt/g/galion/work/horbm-prefix/index/prefix.fst
fi
if [ -z "${GALION_CONVO_REPLIES:-}" ] && [ -f /mnt/g/galion/work/horbm-prefix/index/replies.fst ] && [ -f /mnt/g/galion/work/horbm-prefix/index/replies.pack ]; then
  export GALION_CONVO_REPLIES=/mnt/g/galion/work/horbm-prefix/index
fi

RUSTUP_HOME="${RUSTUP_HOME:-/opt/galion/rustup}"
TOOLCHAIN="$RUSTUP_HOME/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin"
if [ -x "$TOOLCHAIN/cargo" ]; then
  export RUSTUP_HOME
  PATH="$TOOLCHAIN:$PATH"
  export PATH
fi

port_free() {
  python3 - "$1" <<'PY'
import socket, sys
port = int(sys.argv[1])
s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
try:
    s.bind(("127.0.0.1", port))
except OSError:
    sys.exit(1)
finally:
    s.close()
PY
}

if ! port_free "$PORT"; then
  PORT=17884
  if ! port_free "$PORT"; then
    echo "horbm-chat-smoke: no free loopback port" >&2
    exit 1
  fi
fi
if [ "$PORT" = "7881" ]; then
  echo "horbm-chat-smoke: refuses port 7881" >&2
  exit 1
fi

cd "$ROOT"
cargo build --release --manifest-path voice-stack/Cargo.toml -p samantha-local-server
BIN="$CARGO_TARGET_DIR/release/samantha-local"
if [ ! -x "$BIN" ]; then
  BIN="$ROOT/voice-stack/target/release/samantha-local"
fi

LOG="$TMPDIR/horbm-chat-smoke.log"
PIDFILE="$TMPDIR/horbm-chat-smoke.pid"
"$BIN" --text-only --port "$PORT" --ui "$ROOT/voice-stack/local-server/ui" >"$LOG" 2>&1 &
echo $! > "$PIDFILE"
PID=$(cat "$PIDFILE")

cleanup() {
  if [ -n "${PID:-}" ] && kill -0 "$PID" 2>/dev/null; then
    kill "$PID" 2>/dev/null || true
    wait "$PID" 2>/dev/null || true
  fi
  rm -f "$PIDFILE"
}
trap cleanup EXIT INT TERM

ok=0
i=0
while [ "$i" -lt 50 ]; do
  if curl -fsS "http://127.0.0.1:${PORT}/health" >/dev/null 2>&1; then
    ok=1
    break
  fi
  i=$((i + 1))
  sleep 0.1
done
if [ "$ok" != "1" ]; then
  echo "horbm-chat-smoke: server did not start" >&2
  cat "$LOG" >&2 || true
  exit 1
fi

code=$(curl -sS -o /dev/null -w '%{http_code}' "http://127.0.0.1:${PORT}/chat")
if [ "$code" != "200" ]; then
  echo "horbm-chat-smoke: GET /chat returned $code" >&2
  exit 1
fi
echo "GET /chat $code"

SESSION="smoke-$$"
export HORBM_CHAT_LAST="$TMPDIR/horbm-chat-last.json"
ask() {
  label=$1
  text=$2
  body=$(python3 -c 'import json,sys; print(json.dumps({"text": sys.argv[1], "session_id": sys.argv[2]}))' "$text" "$SESSION")
  raw=$(curl -sS -X POST "http://127.0.0.1:${PORT}/api/chat" -H 'Content-Type: application/json' -d "$body")
  python3 - "$label" "$text" "$raw" <<'PY'
import json, os, sys
label, text, raw = sys.argv[1], sys.argv[2], sys.argv[3]
data = json.loads(raw)
reply = data.get("reply", "")
source = data.get("source", "")
card = data.get("card_id")
lat = data.get("latency_ms")
print(f"{label}: text={text!r} reply={reply!r} source={source} card_id={card} latency_ms={lat}")
path = os.environ.get("HORBM_CHAT_LAST")
if path:
    open(path, "w").write(raw)
PY
}

ask greeting "hello"
ask identity "who are you"
WHO=$(python3 -c 'import json,os; print(json.load(open(os.environ["HORBM_CHAT_LAST"]))["reply"])')
ask howare "how are you"
HOW=$(python3 -c 'import json,os; print(json.load(open(os.environ["HORBM_CHAT_LAST"]))["reply"])')
if [ "$WHO" = "$HOW" ]; then
  echo "horbm-chat-smoke: who are you matched how are you" >&2
  exit 1
fi
ask fact "what is a kettle"
ask follow "tell me more"
ask miss "What is the population of Atlantis?"
MISS=$(python3 -c 'import json,os; print(json.load(open(os.environ["HORBM_CHAT_LAST"]))["reply"])')
if [ "$MISS" != "I don't know." ]; then
  echo "horbm-chat-smoke: factual miss was not I don't know." >&2
  exit 1
fi

curl -sS -X POST "http://127.0.0.1:${PORT}/api/chat/reset" -H 'Content-Type: application/json' -d "{\"session_id\":\"$SESSION\"}" >/dev/null

cleanup
trap - EXIT INT TERM

status=$(git -C "$ROOT" status --short)
if [ -n "$status" ]; then
  echo "horbm-chat-smoke: git status is not clean" >&2
  printf '%s\n' "$status" >&2
  exit 1
fi
echo "horbm-chat-smoke: ok"
