#!/bin/sh
# Download the official Xiph FARGAN weight tables into horbm-poc/data/fargan/.
# The tables are not committed. Checksum is the hash Opus autogen.sh uses
# at commit ba1d664ca860a1154afa31081cd2a3f72fc8f2b1.
set -eu

ROOT=$(CDPATH= cd -- "$(dirname "$0")/.." && pwd)
DATA="$ROOT/data/fargan"
HASH=a5177ec6fb7d15058e99e57029746100121f68e4890b1467d4094aa336b6013e
URL="https://media.xiph.org/opus/models/opus_data-${HASH}.tar.gz"

mkdir -p "$DATA"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

curl -fL --retry 3 -o "$TMP/opus_data.tar.gz" "$URL"
echo "$HASH  $TMP/opus_data.tar.gz" | sha256sum -c -
tar -xzf "$TMP/opus_data.tar.gz" -C "$TMP" dnn/fargan_data.c dnn/fargan_data.h
mv "$TMP/dnn/fargan_data.c" "$TMP/dnn/fargan_data.h" "$DATA/"
echo "wrote $DATA/fargan_data.c and fargan_data.h"
