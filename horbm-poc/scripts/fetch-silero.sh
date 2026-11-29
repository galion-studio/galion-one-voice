#!/bin/sh
# Silero VAD v5.1.2 for the duplex barge ear.
#
# Code: https://github.com/snakers4/silero-vad  MIT, permissive.
# Weights: src/silero_vad/data/silero_vad.onnx at tag v5.1.2, MIT, permissive.
# The ONNX file is not committed. This script writes only under
# horbm-poc/data/vad/, which is gitignored.
#
# Exit 0: the file is present and the sha256 matches.
# Exit 1: the download failed or the sha256 did not match.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
DEST="$ROOT/data/vad/silero_vad.onnx"
URL="https://raw.githubusercontent.com/snakers4/silero-vad/v5.1.2/src/silero_vad/data/silero_vad.onnx"
SHA="2623a2953f6ff3d2c1e61740c6cdb7168133479b267dfef114a4a3cc5bdd788f"
mkdir -p "$(dirname "$DEST")"
if [ -f "$DEST" ]; then
  got=$(sha256sum "$DEST" | awk '{print $1}')
  if [ "$got" = "$SHA" ]; then
    echo "silero vad ready: $DEST"
    echo "GALION_SILERO_VAD=$DEST"
    exit 0
  fi
  echo "redo $DEST (sha256 mismatch)"
fi
curl -fL --retry 3 -o "$DEST.part" "$URL"
got=$(sha256sum "$DEST.part" | awk '{print $1}')
if [ "$got" != "$SHA" ]; then
  echo "fetch-silero: sha256 mismatch" >&2
  echo "  expected $SHA" >&2
  echo "  got      $got" >&2
  rm -f "$DEST.part"
  exit 1
fi
mv "$DEST.part" "$DEST"
echo "silero vad ready: $DEST"
echo "GALION_SILERO_VAD=$DEST"
