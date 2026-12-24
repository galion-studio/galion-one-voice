#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Galion Labs
# Guest half of scripts/windows/start-horbm-chat.bat.
# Starts the HORBM text-only chat on 127.0.0.1:7884. Never touches 7881.
set -euo pipefail

PORT="${GALION_HORBM_CHAT_PORT:-7884}"
if [[ "$PORT" == "7881" ]]; then
  echo "refusing port 7881; live Galion One stays there" >&2
  exit 1
fi
if [[ "$PORT" != "7884" ]]; then
  echo "this launcher is pinned to 127.0.0.1:7884" >&2
  exit 1
fi

CHECKOUT="${GALION_WSL_CHECKOUT:-}"
if [[ -z "$CHECKOUT" ]]; then
  if [[ -f /mnt/g/galion/work/galion-one-voice/LOCKS.toml ]]; then
    CHECKOUT=/mnt/g/galion/work/galion-one-voice
  elif [[ -f /mnt/g/galion/src/galion-one-voice/LOCKS.toml ]]; then
    CHECKOUT=/mnt/g/galion/src/galion-one-voice
  else
    echo "checkout not found under /mnt/g/galion/work or /mnt/g/galion/src" >&2
    exit 1
  fi
fi
if [[ ! -f "$CHECKOUT/LOCKS.toml" ]]; then
  echo "checkout missing LOCKS.toml: $CHECKOUT" >&2
  exit 1
fi

INDEX_DIR="${GALION_CONVO_REPLIES:-/mnt/g/galion/work/horbm-prefix/index}"
PREFIX_FST="${GALION_PREFIX_INDEX:-$INDEX_DIR/prefix.fst}"
KNOWLEDGE="${GALION_HORBM_KNOWLEDGE:-/mnt/g/galion/horbm/knowledge}"

export GALION_HORBM_CHAT_PORT=7884
export GALION_HORBM_CHAT_ADDR=127.0.0.1:7884
if [[ -f "$PREFIX_FST" ]]; then
  export GALION_PREFIX_INDEX="$PREFIX_FST"
fi
if [[ -f "$INDEX_DIR/replies.fst" && -f "$INDEX_DIR/replies.pack" ]]; then
  export GALION_CONVO_REPLIES="$INDEX_DIR"
fi
if [[ -d "$KNOWLEDGE" ]]; then
  export GALION_HORBM_KNOWLEDGE="$KNOWLEDGE"
fi

PIDFILE=/tmp/horbm-chat-7884.pid
echo $$ > "$PIDFILE"
cleanup() {
  rm -f "$PIDFILE"
}
trap cleanup EXIT INT TERM

cd "$CHECKOUT"
echo "checkout=$CHECKOUT"
echo "bind=127.0.0.1:7884"
echo "prefix_index=${GALION_PREFIX_INDEX:-unset}"
echo "convo_replies=${GALION_CONVO_REPLIES:-unset}"
echo "knowledge=${GALION_HORBM_KNOWLEDGE:-unset}"

if [[ -n "${GALION_HORBM_CHAT_CMD:-}" ]]; then
  echo "start=GALION_HORBM_CHAT_CMD"
  exec bash -lc "$GALION_HORBM_CHAT_CMD"
fi

if [[ -f "$CHECKOUT/scripts/run-horbm-chat.sh" ]]; then
  echo "start=scripts/run-horbm-chat.sh 7884"
  exec bash "$CHECKOUT/scripts/run-horbm-chat.sh" 7884
fi

UI="$CHECKOUT/voice-stack/local-server/ui"
for bin in \
  /mnt/g/galion/work/target-voice/release/samantha-local \
  "$CHECKOUT/voice-stack/target/release/samantha-local" \
  "$CHECKOUT/voice-stack/local-server/target/release/samantha-local"
do
  if [[ -x "$bin" ]]; then
    echo "start=$bin --text-only --port 7884"
    exec "$bin" --text-only --port 7884 --ui "$UI"
  fi
done

echo "HORBM text-chat server is not in this checkout yet." >&2
echo "Need scripts/run-horbm-chat.sh, or samantha-local --text-only --port 7884." >&2
echo "The live voice server on 127.0.0.1:7881 was not started." >&2
exit 1
