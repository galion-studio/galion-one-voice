#!/bin/sh
# Vosk small English model, CPU only. Gitignored under horbm-poc/data/.
# The model is Apache-2.0, from https://alphacephei.com/vosk/models
# Not committed. A venv is used when python3-venv exists; otherwise pip --target.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
DATA=$(CDPATH= cd -- "$ROOT/.." && pwd)/data
MODEL="$DATA/asr/vosk-model-small-en-us-0.15"
mkdir -p "$DATA/asr"
if [ ! -d "$MODEL" ]; then
  ZIP="$DATA/asr/vosk-model-small-en-us-0.15.zip"
  URL="https://alphacephei.com/vosk/models/vosk-model-small-en-us-0.15.zip"
  curl -fL --retry 3 -o "$ZIP" "$URL"
  unzip -q -d "$DATA/asr" "$ZIP"
  rm -f "$ZIP"
fi
if python3 -c 'import ensurepip' >/dev/null 2>&1; then
  if [ ! -x "$DATA/venv/bin/python" ]; then
    rm -rf "$DATA/venv"
    python3 -m venv "$DATA/venv"
  fi
  "$DATA/venv/bin/pip" install -q vosk
  echo "asr ready: $MODEL"
  echo "wer: $ROOT/scripts/wer.sh"
  exit 0
fi
rm -rf "$DATA/venv"
python3 -m pip install -q --target "$DATA/py" vosk
echo "asr ready: $MODEL"
echo "wer: $ROOT/scripts/wer.sh"
