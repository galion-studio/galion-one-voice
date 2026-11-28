#!/bin/sh
# Run wer.py with the interpreter fetch-asr.sh prepared.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
if [ "$#" -ne 1 ]; then
  echo "usage: wer.sh BENCH_DIR" >&2
  exit 2
fi
if [ -x "$ROOT/data/venv/bin/python" ]; then
  exec "$ROOT/data/venv/bin/python" "$ROOT/scripts/wer.py" "$1"
fi
export PYTHONPATH="$ROOT/data/py${PYTHONPATH:+:$PYTHONPATH}"
exec python3 "$ROOT/scripts/wer.py" "$1"
