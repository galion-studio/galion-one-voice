#!/bin/sh
# Optional HORBM brain files. Does not start a server and does not bind a port.
#
# Downloads, into gitignored directories:
#   vosk-model-en-us-0.22-lgraph  code Apache-2.0, weights Apache-2.0, both permissive
#   vosk-model-small-en-us-0.15   code Apache-2.0, weights Apache-2.0, both permissive
#   libvosk 0.3.45 linux x86_64   Apache-2.0, permissive, no weights
#
# When the English dialogue directory exists, also builds prefix.fst and
# replies.fst / replies.pack. Those files are research-only dialogue text.
# Code that builds them is MIT, permissive. The source dialogues are
# research-only / non-commercial, restrictive. Do not commit the build.
#
# Exit 0: model fetch finished. If the dialogue directory was missing, the
#         reply table was not built and the script says so.
# Exit 1: a download, a checksum, or the reply build failed.
# Exit 2: curl or unzip is missing (from the model scripts).
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
cd "$ROOT"

sh horbm-poc/scripts/fetch-vosk-lgraph.sh
sh scripts/asr/fetch-vosk.sh

RAW="${GALION_DIALOGUE_DIR:-/mnt/g/galion/research-data/dialogue}"
DEST="${GALION_PREFIX_OUT:-/mnt/g/galion/work/horbm-prefix/index}"
if [ ! -d "$RAW" ]; then
  echo "fetch-all-optional: dialogue dir missing ($RAW)."
  echo "Vosk models are on disk. prefix.fst and replies stay off until that directory exists."
  echo "Exit 0 means the model fetch finished and the reply table was not built."
  exit 0
fi

RUSTUP_HOME="${RUSTUP_HOME:-/opt/galion/rustup}"
TOOLCHAIN="$RUSTUP_HOME/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin"
if [ -x "$TOOLCHAIN/cargo" ]; then
  export RUSTUP_HOME
  export PATH="$TOOLCHAIN:$PATH"
fi

mkdir -p "$DEST"
cargo run --release --manifest-path voice-stack/Cargo.toml -p horbm-prefix --bin build-index -- "$RAW" "$DEST"
cargo run --release --manifest-path voice-stack/Cargo.toml -p horbm-prefix --bin build-replies -- "$RAW" "$DEST"
echo "prefix and replies written under $DEST"
echo "Exit 0 means the models and the reply table are on disk. Do not commit them."
