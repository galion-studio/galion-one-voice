#!/bin/sh
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Galion Labs
# Start HORBM text chat on loopback. Default port 7884. Refuses 7881.
# Does not open Vosk, Piper, Matcha, Silero, or a microphone.
#
# Usage: scripts/run-horbm-chat.sh [port]
set -eu

PORT=7884
if [ "$#" -gt 0 ] && printf '%s' "$1" | grep -Eq '^[0-9]+$'; then
  PORT=$1
  shift
fi
if [ "$PORT" = "7881" ]; then
  echo "run-horbm-chat: refuses port 7881" >&2
  exit 1
fi

ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)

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

if [ -z "${GALION_HORBM_KNOWLEDGE:-}" ]; then
  if [ -d /mnt/g/galion/horbm/knowledge ]; then
    GALION_HORBM_KNOWLEDGE=/mnt/g/galion/horbm/knowledge
    export GALION_HORBM_KNOWLEDGE
  fi
fi
if [ -z "${GALION_PREFIX_INDEX:-}" ]; then
  if [ -f /mnt/g/galion/work/horbm-prefix/index/prefix.fst ]; then
    GALION_PREFIX_INDEX=/mnt/g/galion/work/horbm-prefix/index/prefix.fst
    export GALION_PREFIX_INDEX
  fi
fi
if [ -z "${GALION_CONVO_REPLIES:-}" ]; then
  if [ -f /mnt/g/galion/work/horbm-prefix/index/replies.fst ] && [ -f /mnt/g/galion/work/horbm-prefix/index/replies.pack ]; then
    GALION_CONVO_REPLIES=/mnt/g/galion/work/horbm-prefix/index
    export GALION_CONVO_REPLIES
  fi
fi

RUSTUP_HOME="${RUSTUP_HOME:-/opt/galion/rustup}"
TOOLCHAIN="$RUSTUP_HOME/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin"
if [ -x "$TOOLCHAIN/cargo" ]; then
  export RUSTUP_HOME
  PATH="$TOOLCHAIN:$PATH"
  export PATH
fi

cd "$ROOT"
cargo build --release --manifest-path voice-stack/Cargo.toml -p samantha-local-server
BIN="$CARGO_TARGET_DIR/release/samantha-local"
if [ ! -x "$BIN" ]; then
  BIN="$ROOT/voice-stack/target/release/samantha-local"
fi
echo "run-horbm-chat: http://127.0.0.1:${PORT}/chat"
exec "$BIN" --text-only --port "$PORT" --ui "$ROOT/voice-stack/local-server/ui" "$@"
