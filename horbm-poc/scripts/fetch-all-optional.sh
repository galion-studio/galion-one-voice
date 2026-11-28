#!/bin/sh
# Files the duplex server turns on when they are present.
# Writes only under horbm-poc/data/ (gitignored). Does not bind a port.
#
# Fetched: small Vosk model, Piper LJ Speech voice.
# Built, only if the research dialogues are already on disk:
#   horbm-poc/data/prefix/prefix.fst, replies.fst, replies.pack
# Not downloaded: dialogue corpora, the lgraph Vosk model, Matcha.
#
# matcha only if you pass --mouth matcha:
#   sh horbm-poc/m1-mouth/scripts/fetch-matcha.sh
# lgraph is not the default ear. Point GALION_VOSK_MODEL at it yourself:
#   sh horbm-poc/scripts/fetch-vosk-lgraph.sh
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
REPO=$(CDPATH= cd -- "$ROOT/.." && pwd)
DEST="$ROOT/data/prefix"
RAW="${GALION_DIALOGUE_DIR:-/mnt/g/galion/research-data/dialogue}"

sh "$ROOT/m1-mouth/scripts/fetch-asr.sh"
sh "$ROOT/m1-mouth/scripts/fetch-voice.sh"

has_file() {
  dir=$1
  name=$2
  [ -f "$dir/$name" ]
}

prefix_ready() {
  has_file "$DEST" prefix.fst \
    || has_file /mnt/g/galion/work/horbm-prefix/index prefix.fst \
    || has_file "$REPO/voice-stack/horbm-prefix/index" prefix.fst
}

replies_ready() {
  for dir in "$DEST" /mnt/g/galion/work/horbm-prefix/index "$REPO/voice-stack/horbm-prefix/index"; do
    if has_file "$dir" replies.fst && has_file "$dir" replies.pack; then
      return 0
    fi
  done
  return 1
}

if [ ! -d "$RAW" ]; then
  echo "dialogue dir missing ($RAW). prefix and replies stay off until that directory exists. Nothing downloaded."
  exit 0
fi

mkdir -p "$DEST"
if prefix_ready; then
  echo "prefix.fst already present. Not rebuilt."
else
  cargo run --release --manifest-path "$REPO/voice-stack/Cargo.toml" -p horbm-prefix --bin build-index -- "$RAW" "$DEST"
fi
if replies_ready; then
  echo "replies.fst and replies.pack already present. Not rebuilt."
else
  cargo run --release --manifest-path "$REPO/voice-stack/Cargo.toml" -p horbm-prefix --bin build-replies -- "$RAW" "$DEST"
fi
