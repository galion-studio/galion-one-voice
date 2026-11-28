#!/bin/sh
# Start the duplex Samantha server. Loopback only. Default port 7881.
# The laptop does the swap. This script does not touch any other process.
#
# Usage: horbm-poc/scripts/run-duplex.sh [port] [extra samantha-local args]
#
# Required env (no secrets in this file):
#   GALION_HORBM_KNOWLEDGE   card directory
# Optional:
#   GALION_VOSK_MODEL        vosk model directory (am/final.mdl, conf/model.conf).
#                            Unset: the server uses a complete small model under
#                            weights/asr or horbm-poc/data/asr, else lgraph if that
#                            is the only model on disk.
#   GALION_PREFIX_INDEX      prefix.fst or its directory. Unset: loaded when
#                            voice-stack/horbm-prefix/index/prefix.fst (or the
#                            laptop index dir) is already there.
#   GALION_CONVO_REPLIES     replies.fst, replies.pack, or their directory.
#                            Unset: loaded from that same index dir when both files exist.
#   GALION_VOSK_LIB          libvosk.so. Unset: weights/asr/libvosk, else the name libvosk.so.
#   HORBM_DATA               piper/matcha files. Default: horbm-poc/data
#   GALION_DUPLEX_MOUTH      piper (default), matcha, or stub
#   RUSTUP_HOME              default /opt/galion/rustup
#
# rustc 1.100.1. CHIMERA in the duplex crate is edition 2024.
set -eu
PORT=7881
if [ "$#" -gt 0 ] && printf '%s' "$1" | grep -Eq '^[0-9]+$'; then
  PORT=$1
  shift
fi
ROOT=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
RUSTUP_HOME="${RUSTUP_HOME:-/opt/galion/rustup}"
TOOLCHAIN="$RUSTUP_HOME/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin"
if [ ! -x "$TOOLCHAIN/cargo" ]; then
  echo "run-duplex: rustc 1.100.1 not found at $TOOLCHAIN" >&2
  echo "run-duplex: install it with RUSTUP_HOME=$RUSTUP_HOME rustup toolchain install 1.100.1 --profile minimal" >&2
  exit 1
fi
export RUSTUP_HOME
export PATH="$TOOLCHAIN:$PATH"
export HORBM_DATA="${HORBM_DATA:-$ROOT/horbm-poc/data}"
if [ -z "${GALION_HORBM_KNOWLEDGE:-}" ]; then
  echo "run-duplex: set GALION_HORBM_KNOWLEDGE" >&2
  exit 1
fi
cd "$ROOT"
cargo build --release --manifest-path voice-stack/Cargo.toml -p samantha-local-server
exec voice-stack/target/release/samantha-local --port "$PORT" --ui "$ROOT/voice-stack/local-server/ui" "$@"
