#!/bin/sh
# Fetch the CPU files the Galion One start script can turn on.
# Writes under horbm-poc/data/ and weights/ (gitignored). Does not commit.
# Does not download research dialogue. Does not write knowledge cards.
# Does not start a server and does not bind a port.
#
#   sh horbm-poc/scripts/fetch-all-optional.sh
#
# Piper voice and Vosk small-en always run. Matcha and the bigger Vosk
# model stay off unless the matching variable is 1. Reply and prefix
# indexes are built only when /mnt/g/galion/research-data/dialogue (or
# GALION_DIALOGUE_DIR) is already on disk and the output file is missing.
#
# Exit 0: the needed fetches finished, and any index build was skipped or
# finished. Exit 1: a download or a build that was started failed.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
cd "$ROOT"

echo "fetch-all-optional: piper en_US-ljspeech-medium"
echo "  code: sherpa-onnx Apache-2.0, permissive; ONNX Runtime MIT, permissive"
echo "  weights: LJ Speech public domain, permissive. espeak-ng-data (GPL-3.0, restrictive) is deleted by the fetch."
sh horbm-poc/m1-mouth/scripts/fetch-voice.sh

echo "fetch-all-optional: vosk-model-small-en-us-0.15 and libvosk 0.3.45"
echo "  code: vosk-api / libvosk Apache-2.0, permissive"
echo "  weights: Apache-2.0, permissive"
bash scripts/asr/fetch-vosk.sh

if [ "${GALION_FETCH_VOSK_LGRAPH:-}" = "1" ]; then
  echo "fetch-all-optional: vosk-model-en-us-0.22-lgraph (explicit)"
  echo "  code and weights: Apache-2.0, permissive. Not the default ear."
  sh horbm-poc/scripts/fetch-vosk-lgraph.sh
else
  echo "fetch-all-optional: vosk lgraph skipped. Set GALION_FETCH_VOSK_LGRAPH=1. The small model stays the default."
fi

if [ "${GALION_FETCH_MATCHA:-}" = "1" ]; then
  echo "fetch-all-optional: matcha (explicit). Code Apache-2.0 / MIT, weights Apache-2.0, permissive."
  sh horbm-poc/m1-mouth/scripts/fetch-matcha.sh
else
  echo "fetch-all-optional: matcha skipped. Set GALION_FETCH_MATCHA=1, then --mouth matcha. Piper stays the mouth."
fi

RAW="${GALION_DIALOGUE_DIR:-/mnt/g/galion/research-data/dialogue}"
if [ -d /mnt/g/galion/work/horbm-prefix ]; then
  DEST="${GALION_PREFIX_INDEX_DIR:-/mnt/g/galion/work/horbm-prefix/index}"
else
  DEST="${GALION_PREFIX_INDEX_DIR:-$ROOT/horbm-poc/data/prefix}"
fi

if [ ! -d "$RAW" ]; then
  echo "fetch-all-optional: prefix and replies off ($RAW is not a directory)."
  echo "  The English conversational sources are research-only / non-commercial. This script does not download them."
  echo "  Code that would build them: horbm-prefix MIT, permissive. fst MIT OR Unlicense, permissive. No weights."
  echo "  Built files mix CC BY-NC and CC BY-NC-SA (restrictive) with CC BY 4.0 (permissive). Do not commit them."
  exit 0
fi

RUSTUP_HOME="${RUSTUP_HOME:-/opt/galion/rustup}"
TOOLCHAIN="$RUSTUP_HOME/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin"
if [ -x "$TOOLCHAIN/cargo" ]; then
  export RUSTUP_HOME
  export PATH="$TOOLCHAIN:$PATH"
fi
if ! command -v cargo >/dev/null 2>&1; then
  echo "fetch-all-optional: cargo not found; indexes were not built" >&2
  exit 1
fi

mkdir -p "$DEST"
if [ -f "$DEST/prefix.fst" ]; then
  echo "fetch-all-optional: prefix.fst already present ($DEST)"
else
  echo "fetch-all-optional: building prefix.fst into $DEST (not committed)"
  cargo run --release --manifest-path voice-stack/Cargo.toml -p horbm-prefix --bin build-index -- "$RAW" "$DEST"
fi
if [ -f "$DEST/replies.fst" ] && [ -f "$DEST/replies.pack" ]; then
  echo "fetch-all-optional: replies already present ($DEST)"
else
  echo "fetch-all-optional: building replies into $DEST (not committed)"
  cargo run --release --manifest-path voice-stack/Cargo.toml -p horbm-prefix --bin build-replies -- "$RAW" "$DEST"
fi
echo "fetch-all-optional: done. GALION_PREFIX_INDEX=$DEST"
echo "fetch-all-optional: GALION_CONVO_REPLIES=$DEST"
