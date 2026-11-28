#!/bin/sh
# Piper en_US-ljspeech-medium and the English lexicon.
# Lands in horbm-poc/data/piper/, which is gitignored. Never commit it.
# espeak-ng-data ships inside the voice archive and is GPL-3.0. This script
# deletes that directory. The mouth uses the lexicon, not espeak-ng.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
DATA=$(CDPATH= cd -- "$ROOT/.." && pwd)/data
VOICE="$DATA/piper/vits-piper-en_US-ljspeech-medium"
LEX="$DATA/piper/lexicon-en-us.txt"
mkdir -p "$DATA/piper"
if [ ! -f "$VOICE/en_US-ljspeech-medium.onnx" ] || [ ! -f "$VOICE/tokens.txt" ]; then
  TAR="$DATA/piper/vits-piper-en_US-ljspeech-medium.tar.bz2"
  URL="https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/vits-piper-en_US-ljspeech-medium.tar.bz2"
  curl -fL --retry 3 -o "$TAR" "$URL"
  tar -xjf "$TAR" -C "$DATA/piper"
  rm -f "$TAR"
fi
rm -rf "$VOICE/espeak-ng-data"
if [ ! -f "$LEX" ]; then
  URL="https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/lexicon-en-us.txt"
  curl -fL --retry 3 -o "$LEX" "$URL"
fi
echo "voice ready: $VOICE"
echo "lexicon: $LEX"
