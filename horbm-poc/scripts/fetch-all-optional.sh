#!/bin/sh
# Fetch the optional files the 7881 server turns on when they are already
# on disk. Writes only under gitignored paths. Does not start a server,
# does not bind a port, and does not download the research-only dialogues.
#
# Code and weights (see horbm-poc/CREDITS.md and voice-stack/horbm-prefix/CREDITS.md):
#   libvosk and vosk-model-small-en-us-0.15     Apache-2.0, permissive
#   sherpa-onnx and the Piper LJ Speech voice   Apache-2.0 code, public-domain voice, permissive
#   espeak-ng-data inside the voice archive      GPL-3.0, restrictive; fetch-voice.sh deletes it
#   Silero VAD v5.1.2 onnx                       MIT code and MIT weights, permissive
#   prefix.fst / replies.fst / replies.pack      built locally; dialogue mix is research-only
#                                                (CC BY-NC and CC BY-NC-SA are restrictive)
#
# Exit 0: the fetch scripts that ran finished. Exit 1: a fetch failed.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
cd "$ROOT"

bash voice-stack/asr/scripts/fetch-models.sh
sh horbm-poc/m1-mouth/scripts/fetch-voice.sh
sh horbm-poc/scripts/fetch-silero.sh

# Matcha is off unless --mouth matcha. Fetch it only when asked.
if [ "${FETCH_MATCHA:-}" = "1" ]; then
  sh horbm-poc/m1-mouth/scripts/fetch-matcha.sh
fi

# The bigger Vosk model is not the default. Fetch it only when asked.
if [ "${FETCH_LGRAPH:-}" = "1" ]; then
  sh horbm-poc/scripts/fetch-vosk-lgraph.sh
fi

echo "prefix.fst and replies.fst are not downloaded."
echo "On the laptop, after the research dialogues are already under /mnt/g/galion/research-data/dialogue:"
echo "  cargo run --release --manifest-path voice-stack/Cargo.toml -p horbm-prefix --bin build-replies -- \\"
echo "    /mnt/g/galion/research-data/dialogue \\"
echo "    /mnt/g/galion/work/horbm-prefix/index"
echo "Exit 0 writes replies.fst and replies.pack. Do not commit them."
