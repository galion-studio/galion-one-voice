#!/bin/sh
# Run wer.py with the interpreter fetch-asr.sh prepared.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
DATA=$(CDPATH= cd -- "$ROOT/.." && pwd)/data
if [ "$#" -eq 1 ]; then
  set -- "$1"
elif [ "$#" -eq 2 ]; then
  set -- "$1" "$2"
else
  echo "usage: wer.sh BENCH_DIR    or    wer.sh FILE.wav \"reference text\"" >&2
  exit 2
fi
if [ -x "$DATA/venv/bin/python" ]; then
  exec "$DATA/venv/bin/python" "$ROOT/scripts/wer.py" "$@"
fi
export PYTHONPATH="$DATA/py${PYTHONPATH:+:$PYTHONPATH}"
exec python3 "$ROOT/scripts/wer.py" "$@"
