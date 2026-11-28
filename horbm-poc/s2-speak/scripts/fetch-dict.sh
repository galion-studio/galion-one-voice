#!/bin/sh
# CMUdict in the form CHIMERA's EnglishG2P reads (word<TAB>PHONES), gzip.
# Lands in s2-speak/data/, which is gitignored. Never commit it.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
DEST="$ROOT/data/cmudict.txt.gz"
mkdir -p "$ROOT/data"
if [ -f "$DEST" ]; then
  echo "already present: $DEST"
  exit 0
fi
if [ -n "${CHIMERA_SRC:-}" ] && [ -f "$CHIMERA_SRC/public/data/cmudict.txt.gz" ]; then
  cp "$CHIMERA_SRC/public/data/cmudict.txt.gz" "$DEST"
  echo "copied from CHIMERA_SRC to $DEST"
  exit 0
fi
REV=68b4bc7b68c33a458ec784f3f58a76672f1c7a19
URL="https://raw.githubusercontent.com/jamesondh/chimera-vocal-synth/${REV}/public/data/cmudict.txt.gz"
curl -fsSL "$URL" -o "$DEST"
echo "fetched $DEST"
