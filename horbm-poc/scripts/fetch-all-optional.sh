#!/bin/sh
# Optional CPU models for the Galion One voice stack.
# Writes under gitignored paths only. Does not commit anything.
#
# Fetched:
#   Piper LJ Speech voice (Apache-2.0 weights, permissive; sherpa-onnx code Apache-2.0)
#   Matcha + Vocos (Apache-2.0 weights, permissive; Matcha-TTS code MIT, Vocos code MIT)
#   Vosk small-en + libvosk (Apache-2.0 code and weights, permissive)
#
# Not fetched:
#   vosk-model-en-us-0.22-lgraph — heavier. Used only when the small model is absent.
#     sh horbm-poc/scripts/fetch-vosk-lgraph.sh
#   Silero VAD — half-duplex child, not the duplex gate.
#     sh voice-stack/vad/scripts/fetch-cc0.sh
#   Chatterbox clone weights — CPU is not realtime, CUDA is a GPU. Not the 7881 mouth.
#
# Exit 0: the three fetches finished and printed their paths.
# Exit 1: a download or unpack failed. Nothing was committed.
set -eu
POC=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
REPO=$(CDPATH= cd -- "$POC/.." && pwd)

echo "piper voice"
sh "$POC/m1-mouth/scripts/fetch-voice.sh"

echo "matcha and vocos"
sh "$POC/m1-mouth/scripts/fetch-matcha.sh"

echo "vosk small-en and libvosk"
bash "$REPO/voice-stack/asr/scripts/fetch-models.sh"

echo "fetch-all-optional: done"
echo "Piper stays the duplex mouth when its files are present."
echo "Matcha is used only when the Piper files are missing, or with --mouth matcha."
echo "Leave GALION_VOSK_MODEL unset to use the small model when it is on disk."
