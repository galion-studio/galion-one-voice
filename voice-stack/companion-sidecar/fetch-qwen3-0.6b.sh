#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Galion Labs
#
# Fetch Qwen3-0.6B Q4_K_M weights into gitignored data/.
# Checks for a local llama-server or ollama. No root required.
# Does not start a server.
set -euo pipefail
cd "$(dirname "$0")"

MANIFEST="$PWD/weights.json"
DATA="$PWD/data"
need() { command -v "$1" >/dev/null 2>&1; }

if ! need python3; then
  echo "fetch-qwen3-0.6b: python3 is required"
  exit 2
fi
if ! need curl; then
  echo "fetch-qwen3-0.6b: curl is required"
  exit 2
fi
if ! need sha256sum; then
  echo "fetch-qwen3-0.6b: sha256sum is required"
  exit 2
fi

FILENAME="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["filename"])' "$MANIFEST")"
URL="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["url"])' "$MANIFEST")"
SHA="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["sha256"])' "$MANIFEST")"
DEST="$DATA/$FILENAME"

mkdir -p "$DATA"
printf '*\n!.gitignore\n' > "$DATA/.gitignore"

sha_ok() { [ -f "$1" ] && [ "$(sha256sum "$1" | awk '{print $1}')" = "$SHA" ]; }

if sha_ok "$DEST"; then
  echo "ok   $DEST"
else
  echo "get  $URL"
  curl -fL --retry 3 -A "galion-companion-sidecar" -o "$DEST.part" "$URL"
  if sha_ok "$DEST.part"; then
    mv "$DEST.part" "$DEST"
    echo "ok   $DEST"
  else
    rm -f "$DEST.part"
    echo "fetch-qwen3-0.6b: sha256 mismatch for $URL"
    exit 1
  fi
fi

find_bin() {
  local name="$1"
  if command -v "$name" >/dev/null 2>&1; then
    command -v "$name"
    return 0
  fi
  local candidate
  for candidate in \
    "$HOME/.local/bin/$name" \
    "$HOME/llama.cpp/build/bin/$name" \
    "$HOME/src/llama.cpp/build/bin/$name" \
    "/usr/local/bin/$name"
  do
    if [ -x "$candidate" ]; then
      echo "$candidate"
      return 0
    fi
  done
  return 1
}

LLAMA_BIN=""
OLLAMA_BIN=""
if LLAMA_BIN="$(find_bin llama-server)"; then
  echo "ok   llama-server $LLAMA_BIN"
else
  echo "missing llama-server"
fi
if OLLAMA_BIN="$(find_bin ollama)"; then
  echo "ok   ollama $OLLAMA_BIN"
else
  echo "missing ollama"
fi

echo
echo "Weights license: Apache-2.0 (Qwen3-0.6B). Runtime stays out of process."
echo "No root is required. This script does not install packages and does not start a listener."
echo
if [ -n "$LLAMA_BIN" ]; then
  echo "Start llama-server on loopback 11435:"
  echo "  $LLAMA_BIN -m \"$DEST\" --host 127.0.0.1 --port 11435 -ngl 0 -c 2048 --jinja"
elif [ -n "$OLLAMA_BIN" ]; then
  echo "llama-server was not found. Ollama is present."
  echo "Pull the small Qwen3 tag, then leave ollama on 127.0.0.1:11434:"
  echo "  ollama pull qwen3:0.6b"
else
  echo "Neither llama-server nor ollama is on PATH or in the usual user-local folders."
  echo "Install one of them in your home directory, without root:"
  echo "  llama.cpp CPU build: https://github.com/ggml-org/llama.cpp"
  echo "    cmake -B build -DGGML_NATIVE=ON && cmake --build build --config Release -j"
  echo "    then put build/bin/llama-server on PATH or in ~/.local/bin"
  echo "  ollama user install: https://ollama.com/download"
  echo "    after install: ollama pull qwen3:0.6b"
fi
echo
echo "Then start the sidecar only when you want it:"
echo "  python3 server.py --listen --port 7883"
