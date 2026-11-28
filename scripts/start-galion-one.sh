#!/bin/sh
# Start the Galion One duplex server on 127.0.0.1. Default port 7882.
# Does not bind 7881. Does not start, stop, or signal any other process.
# Nothing listens until the binary is exec'd, and that bind is loopback.
#
# Optional pieces turn on when their files are already on disk. A missing
# file stays off. This script prints on/off and why. GET /health repeats
# prefix_index, prefix_index_why, convo_replies, and convo_replies_why.
# A miss stays "I don't know." Knowledge cards are not written.
#
# Usage:
#   scripts/start-galion-one.sh
#   scripts/start-galion-one.sh --port 7883
#   scripts/start-galion-one.sh -- --mouth stub
# Exit 0: the server stopped with Ctrl-C.
# Exit 1: port 7881 was asked, the toolchain is missing, or the build failed.
# Exit 2: bad usage or a port that is not 1..65535.
set -eu

PORT=7882
while [ "$#" -gt 0 ]; do
  case "$1" in
    --help|-h)
      echo "usage: scripts/start-galion-one.sh [--port PORT] [-- samantha-local args]"
      echo "default bind 127.0.0.1:7882. 7881 is refused."
      exit 0
      ;;
    --port)
      PORT=${2:?start-galion-one: --port needs a number}
      shift 2
      ;;
    --)
      shift
      break
      ;;
    *)
      if printf '%s' "$1" | grep -Eq '^[0-9]+$'; then
        PORT=$1
        shift
      else
        break
      fi
      ;;
  esac
done

case "$PORT" in
  ''|*[!0-9]*)
    echo "start-galion-one: port must be a number, got $PORT" >&2
    exit 2
    ;;
esac
if [ "$PORT" -lt 1 ] || [ "$PORT" -gt 65535 ]; then
  echo "start-galion-one: port must be 1..65535, got $PORT" >&2
  exit 2
fi
if [ "$PORT" = "7881" ]; then
  echo "start-galion-one: 7881 is the live service. Use 7882." >&2
  exit 1
fi

ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
note() { printf 'galion-one: %s\n' "$1"; }

vosk_ready() {
  [ -f "$1/am/final.mdl" ] && [ -f "$1/conf/model.conf" ]
}

first_vosk() {
  for dir in \
    "$HORBM_DATA/asr/vosk-model-small-en-us-0.15" \
    "$ROOT/weights/asr/vosk-model-small-en-us-0.15" \
    "$ROOT/var/asr/vosk-model-small-en-us-0.15" \
    "/mnt/g/galion/work/horbm-poc/data/asr/vosk-model-small-en-us-0.15"
  do
    if vosk_ready "$dir"; then
      printf '%s\n' "$dir"
      return 0
    fi
  done
  return 1
}

first_file() {
  for path in "$@"; do
    if [ -f "$path" ]; then
      printf '%s\n' "$path"
      return 0
    fi
  done
  return 1
}

export HORBM_DATA="${HORBM_DATA:-$ROOT/horbm-poc/data}"

if [ -n "${GALION_VOSK_MODEL:-}" ] && vosk_ready "$GALION_VOSK_MODEL"; then
  note "vosk: on ($GALION_VOSK_MODEL, already set)"
elif found=$(first_vosk); then
  export GALION_VOSK_MODEL=$found
  note "vosk: on ($GALION_VOSK_MODEL, small model)"
else
  unset GALION_VOSK_MODEL || true
  note "vosk: off (small model not found). sh scripts/asr/fetch-vosk.sh"
fi
if [ -d "$HORBM_DATA/asr/vosk-model-en-us-0.22-lgraph" ] || [ -d "$ROOT/horbm-poc/data/asr/vosk-model-en-us-0.22-lgraph" ]; then
  note "vosk lgraph: present, not selected. The small model stays the default."
fi

if [ -n "${GALION_VOSK_LIB:-}" ] && [ -f "$GALION_VOSK_LIB" ]; then
  note "vosk lib: on ($GALION_VOSK_LIB, already set)"
elif found=$(first_file \
  "$HORBM_DATA/asr/libvosk/libvosk.so" \
  "$ROOT/weights/asr/libvosk/libvosk.so" \
  "$ROOT/var/asr/libvosk/libvosk.so")
then
  export GALION_VOSK_LIB=$found
  note "vosk lib: on ($GALION_VOSK_LIB)"
else
  note "vosk lib: default (GALION_VOSK_LIB unset; the server tries libvosk.so)"
fi

if [ -n "${GALION_HORBM_KNOWLEDGE:-}" ] && [ -d "$GALION_HORBM_KNOWLEDGE" ]; then
  note "knowledge: on ($GALION_HORBM_KNOWLEDGE, already set). Cards are not written."
elif [ -d /mnt/g/galion/horbm/knowledge ]; then
  export GALION_HORBM_KNOWLEDGE=/mnt/g/galion/horbm/knowledge
  note "knowledge: on ($GALION_HORBM_KNOWLEDGE). Cards are not written."
else
  note "knowledge: unset (no laptop card directory). The server uses its existing fallback. This script does not copy cards."
fi

if [ -z "${GALION_EOT_SILENCE_MS:-}" ]; then
  export GALION_EOT_SILENCE_MS=640
fi
note "eot silence: ${GALION_EOT_SILENCE_MS} ms (server clamps 480-720)"

prefix_candidates="
$ROOT/voice-stack/horbm-prefix/index/prefix.fst
$ROOT/horbm-prefix/index/prefix.fst
$ROOT/horbm-poc/data/prefix/prefix.fst
/mnt/g/galion/work/horbm-prefix/index/prefix.fst
"
if [ -n "${GALION_PREFIX_INDEX:-}" ]; then
  note "prefix index: env set ($GALION_PREFIX_INDEX). The server reports on/off and why."
elif found=$(first_file $prefix_candidates); then
  export GALION_PREFIX_INDEX=$(dirname "$found")
  note "prefix index: on ($GALION_PREFIX_INDEX)"
else
  note "prefix index: off (prefix.fst not found). Research dialogue is not downloaded."
fi

reply_dir_of() {
  if [ -f "$1/replies.fst" ] && [ -f "$1/replies.pack" ]; then
    printf '%s\n' "$1"
    return 0
  fi
  return 1
}

if [ -n "${GALION_CONVO_REPLIES:-}" ]; then
  note "convo replies: env set ($GALION_CONVO_REPLIES). The server reports on/off and why."
else
  reply_on=
  for dir in \
    "${GALION_PREFIX_INDEX:-}" \
    "$ROOT/voice-stack/horbm-prefix/index" \
    "$ROOT/horbm-prefix/index" \
    "$ROOT/horbm-poc/data/prefix" \
    "/mnt/g/galion/work/horbm-prefix/index"
  do
    [ -n "$dir" ] || continue
    if reply_dir_of "$dir" >/dev/null; then
      export GALION_CONVO_REPLIES=$dir
      reply_on=1
      note "convo replies: on ($GALION_CONVO_REPLIES)"
      break
    fi
  done
  if [ -z "$reply_on" ]; then
    note "convo replies: off (replies.fst and replies.pack not found). Research dialogue is not downloaded."
  fi
fi

export GALION_DUPLEX_MOUTH="${GALION_DUPLEX_MOUTH:-piper}"
case "$GALION_DUPLEX_MOUTH" in
  piper)
    voice="$HORBM_DATA/piper/vits-piper-en_US-ljspeech-medium/en_US-ljspeech-medium.onnx"
    if [ -f "$voice" ]; then
      note "mouth: on (piper, $voice)"
    else
      note "mouth: piper selected, voice file missing ($voice). sh horbm-poc/m1-mouth/scripts/fetch-voice.sh"
    fi
    ;;
  matcha)
    note "mouth: matcha (explicit). Not the default. Piper is the 7881 mouth."
    ;;
  stub)
    note "mouth: stub (180 Hz tone, explicit). Not the live mouth."
    ;;
  *)
    note "mouth: $GALION_DUPLEX_MOUTH (explicit). The server accepts piper, matcha, or stub."
    ;;
esac

export GALION_VOICE_WS="127.0.0.1:$PORT"
note "bind: $GALION_VOICE_WS"

RUSTUP_HOME="${RUSTUP_HOME:-/opt/galion/rustup}"
TOOLCHAIN="$RUSTUP_HOME/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin"
if [ -x "$TOOLCHAIN/cargo" ]; then
  export RUSTUP_HOME
  export PATH="$TOOLCHAIN:$PATH"
else
  note "rustc 1.100.1 not at $TOOLCHAIN; using cargo on PATH"
fi
if ! command -v cargo >/dev/null 2>&1; then
  echo "start-galion-one: cargo not found" >&2
  exit 1
fi

cd "$ROOT"
cargo build --release --manifest-path voice-stack/Cargo.toml -p samantha-local-server
exec voice-stack/target/release/samantha-local \
  --port "$PORT" \
  --ui "$ROOT/voice-stack/local-server/ui" \
  "$@"
