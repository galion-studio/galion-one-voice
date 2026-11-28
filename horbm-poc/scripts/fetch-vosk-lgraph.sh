#!/bin/sh
# Optional bigger CPU Vosk model. Used when GALION_VOSK_MODEL is unset.
#
# Code: vosk-api / libvosk (https://github.com/alphacep/vosk), Apache-2.0.
#       Permissive. No weights in that repository.
# Weights: vosk-model-en-us-0.22-lgraph, Apache-2.0, from
#       https://alphacephei.com/vosk/models . Permissive.
#       Published word error on that page: 7.82 (librispeech), 8.20 (tedlium).
#       Those figures are Alpha Cephei's, not a measurement from this repo.
#
# Unpacked under horbm-poc/data/asr/ (gitignored). When GALION_VOSK_MODEL
# is unset, samantha-local uses this directory if am/final.mdl is here.
# An explicit GALION_VOSK_MODEL still wins, including the small model.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
DATA="$ROOT/data/asr"
MODEL="$DATA/vosk-model-en-us-0.22-lgraph"
URL="https://alphacephei.com/vosk/models/vosk-model-en-us-0.22-lgraph.zip"
mkdir -p "$DATA"
if [ -f "$MODEL/am/final.mdl" ] && [ -f "$MODEL/conf/model.conf" ]; then
  echo "vosk lgraph ready: $MODEL"
  echo "Leave GALION_VOSK_MODEL unset to use this directory. Set it to keep another model."
  exit 0
fi
ZIP="$DATA/vosk-model-en-us-0.22-lgraph.zip"
curl -fL --retry 3 -o "$ZIP" "$URL"
unzip -q -d "$DATA" "$ZIP"
rm -f "$ZIP"
if [ ! -f "$MODEL/am/final.mdl" ] || [ ! -f "$MODEL/conf/model.conf" ]; then
  echo "fetch-vosk-lgraph: model files missing after unzip" >&2
  exit 1
fi
echo "vosk lgraph ready: $MODEL"
echo "Leave GALION_VOSK_MODEL unset to use this directory. Set it to keep another model."
