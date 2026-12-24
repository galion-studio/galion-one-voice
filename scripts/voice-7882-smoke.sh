#!/bin/sh
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Galion Labs
#
# Laptop smoke gate for the Galion One test server on 127.0.0.1:7882.
# Run only on Maciej's laptop, in WSL Ubuntu. This script does not start,
# stop, or bind a server, and it never talks to 7881.
#
# Usage, from the repo root, after the 7882 test server is already up:
#   sh scripts/voice-7882-smoke.sh
#
# Exit 0 = PASS. Any other exit = FAIL.

set -eu

HOST=127.0.0.1
PORT=7882
BASE="http://${HOST}:${PORT}"

if [ "${PORT}" = "7881" ]; then
  echo "voice-7882-smoke: 7881 is the live service. Use 7882." >&2
  exit 2
fi

need() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "voice-7882-smoke: missing $1" >&2
    exit 1
  fi
}

need curl
need python3

fail() {
  echo "FAIL: $1" >&2
  echo "exit 1 = FAIL"
  exit 1
}

json_field() {
  python3 -c 'import json,sys
raw=sys.stdin.read()
try:
    data=json.loads(raw)
except Exception:
    sys.exit(3)
key=sys.argv[1]
val=data.get(key,"")
if val is None:
    val=""
print(val)' "$1"
}

say() {
  text=$1
  curl -sf -X POST "${BASE}/v2/say" \
    -H "Content-Type: application/json" \
    --data "$(python3 -c 'import json,sys; print(json.dumps({"text": sys.argv[1]}))' "$text")"
}

echo "voice-7882-smoke: ${BASE} (never 7881)"

health=$(curl -sf "${BASE}/health") || fail "GET /health on ${BASE} failed. Start the test server on 127.0.0.1:7882 first."
echo "health: ${health}"

hello=$(say "hello") || fail "POST /v2/say hello"
hello_reply=$(printf '%s' "$hello" | json_field reply) || fail "hello reply was not JSON"
echo "hello -> ${hello_reply}"
[ -n "$hello_reply" ] || fail "hello returned an empty reply"
printf '%s' "$hello_reply" | grep -qi quran && fail "hello returned a Quran card"

how=$(say "how are you") || fail "POST /v2/say how are you"
how_reply=$(printf '%s' "$how" | json_field reply) || fail "how are you reply was not JSON"
echo "how are you -> ${how_reply}"
[ "$how_reply" = "I'm here." ] || fail "how are you must reply exactly: I'm here."

name=$(say "what's your name") || fail "POST /v2/say what's your name"
name_reply=$(printf '%s' "$name" | json_field reply) || fail "what's your name reply was not JSON"
echo "what's your name -> ${name_reply}"
[ "$name_reply" = "I'm Galion." ] || fail "what's your name must reply exactly: I'm Galion."
printf '%s' "$name" | grep -qi quran && fail "what's your name returned a Quran card"
printf '%s' "$name_reply" | grep -qi quran && fail "what's your name reply contains Quran"

kettle=$(say "what is a kettle") || fail "POST /v2/say what is a kettle"
kettle_reply=$(printf '%s' "$kettle" | json_field reply) || fail "kettle reply was not JSON"
echo "what is a kettle -> ${kettle_reply}"
[ "$kettle_reply" = "I don't know." ] || fail "what is a kettle must reply exactly: I don't know."

page=$(curl -sf "${BASE}/") || fail "GET / failed"
printf '%s' "$page" | grep -q "echoCancellation:true" || fail "Galion One page is missing echoCancellation:true"
printf '%s' "$page" | grep -q "noiseSuppression:true" || fail "Galion One page is missing noiseSuppression:true"
printf '%s' "$page" | grep -q "autoGainControl:true" || fail "Galion One page is missing autoGainControl:true"

TMPDIR_SMOKE=$(mktemp -d "${TMPDIR:-/tmp}/voice-7882-smoke.XXXXXX")
trap 'rm -rf "$TMPDIR_SMOKE"' EXIT

synth() {
  phrase=$1
  out=$2
  if command -v espeak-ng >/dev/null 2>&1; then
    espeak-ng -w "$out" -s 140 "$phrase"
    return 0
  fi
  if command -v espeak >/dev/null 2>&1; then
    espeak -w "$out" -s 140 "$phrase"
    return 0
  fi
  return 1
}

WAV_A="${GALION_SMOKE_WAV_A:-$TMPDIR_SMOKE/hello.wav}"
WAV_B="${GALION_SMOKE_WAV_B:-$TMPDIR_SMOKE/how-are-you.wav}"

if [ ! -f "$WAV_A" ]; then
  synth "hello" "$WAV_A" || fail "need espeak-ng, espeak, or GALION_SMOKE_WAV_A for the first POST /v1/turn"
fi
if [ ! -f "$WAV_B" ]; then
  synth "how are you" "$WAV_B" || fail "need espeak-ng, espeak, or GALION_SMOKE_WAV_B for the second POST /v1/turn"
fi

turn_a=$(curl -sf -X POST "${BASE}/v1/turn" -H "Content-Type: audio/wav" --data-binary @"$WAV_A") \
  || fail "first POST /v1/turn"
turn_b=$(curl -sf -X POST "${BASE}/v1/turn" -H "Content-Type: audio/wav" --data-binary @"$WAV_B") \
  || fail "second POST /v1/turn"

heard_a=$(printf '%s' "$turn_a" | json_field heard) || fail "first /v1/turn was not JSON"
heard_b=$(printf '%s' "$turn_b" | json_field heard) || fail "second /v1/turn was not JSON"
reply_a=$(printf '%s' "$turn_a" | json_field reply) || fail "first /v1/turn reply missing"
reply_b=$(printf '%s' "$turn_b" | json_field reply) || fail "second /v1/turn reply missing"

echo "turn 1 heard -> ${heard_a}"
echo "turn 1 reply -> ${reply_a}"
echo "turn 2 heard -> ${heard_b}"
echo "turn 2 reply -> ${reply_b}"

[ -n "$heard_a" ] || fail "first take heard nothing. Vosk did not return a line."
[ -n "$heard_b" ] || fail "second take heard nothing. Vosk did not return a line."

# Sticky bleed: the second transcript must not keep the first take's words
# in front of the new line.
python3 - "$heard_a" "$heard_b" <<'PY' || fail "second take still contains the first take. Sticky Vosk bleed."
import sys
a = " ".join(sys.argv[1].lower().split())
b = " ".join(sys.argv[2].lower().split())
if not a or not b:
    sys.exit(1)
if b.startswith(a + " ") or (a in b and b != a and len(b) > len(a) + 2):
    sys.exit(1)
PY

printf '%s' "$reply_b" | grep -qi quran && fail "second take returned a Quran card"

echo
echo "Manual real-mic checklist on http://127.0.0.1:7882/"
echo "1. Open the page in the Windows browser. Allow the mic. Tap Talk."
echo "2. Say: hello. Expect a greeting, not a card dump."
echo "3. Say: how are you. Expect: I'm here."
echo "4. Say: what's your name. Expect: I'm Galion. Never a Quran line."
echo "5. Say: what is a kettle. Expect exactly: I don't know."
echo "6. Let a reply play, then speak over it. Playback stops at once."
echo "7. Pause after a sentence. The take should close; the next sentence is a new turn."
echo
echo "PASS"
echo "exit 0 = PASS"
exit 0
