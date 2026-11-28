#!/bin/sh
# Mouth files for the duplex loop. Writes under horbm-poc/data/, which is
# gitignored. Does not start a server and does not bind a port.
#
# Matcha needs the English lexicon from fetch-voice.sh plus the acoustic
# model and vocoder from fetch-matcha.sh. Piper can speak with the lexicon
# and the Piper voice alone.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
sh "$ROOT/m1-mouth/scripts/fetch-voice.sh"
sh "$ROOT/m1-mouth/scripts/fetch-matcha.sh"
echo "optional mouths ready under $ROOT/data"
