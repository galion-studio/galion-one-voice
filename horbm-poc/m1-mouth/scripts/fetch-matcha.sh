#!/bin/sh
# Matcha English LJ Speech acoustic model and the vocos vocoder.
# Lands in horbm-poc/data/matcha/, which is gitignored. Never commit it.
# The lexicon is the same file fetch-voice.sh downloads.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
DATA=$(CDPATH= cd -- "$ROOT/.." && pwd)/data
MODEL="$DATA/matcha/matcha-icefall-en_US-ljspeech"
VOCOS="$DATA/matcha/vocos-22khz-univ.onnx"
LEX="$DATA/piper/lexicon-en-us.txt"
mkdir -p "$DATA/matcha"
if [ ! -f "$MODEL/model-steps-3.onnx" ] || [ ! -f "$MODEL/tokens.txt" ]; then
  TAR="$DATA/matcha/matcha-icefall-en_US-ljspeech.tar.bz2"
  URL="https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/matcha-icefall-en_US-ljspeech.tar.bz2"
  curl -fL --retry 3 -o "$TAR" "$URL"
  tar -xjf "$TAR" -C "$DATA/matcha"
  rm -f "$TAR"
fi
# The archive ships espeak-ng-data (GPL-3.0). The mouth uses the lexicon.
rm -rf "$MODEL/espeak-ng-data"
if [ ! -f "$VOCOS" ]; then
  URL="https://github.com/k2-fsa/sherpa-onnx/releases/download/vocoder-models/vocos-22khz-univ.onnx"
  curl -fL --retry 3 -o "$VOCOS" "$URL"
fi
if [ ! -f "$LEX" ]; then
  URL="https://github.com/k2-fsa/sherpa-onnx/releases/download/tts-models/lexicon-en-us.txt"
  curl -fL --retry 3 -o "$LEX" "$URL"
fi
echo "matcha ready: $MODEL"
echo "vocoder: $VOCOS"
echo "lexicon: $LEX"
