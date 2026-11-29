#!/bin/sh
# A/B the small Vosk model against vosk-model-en-us-0.22-lgraph on three lines:
# "how are you", "what's your name", "where is the kettle".
#
# Prints, per model and per wav: transcript, WER against the reference,
# and the per-80 ms accept_waveform time (p95 and max).
#
# Optional third ear: sherpa streaming Zipformer en 20M.
# License card: https://huggingface.co/csukuangfj/sherpa-onnx-streaming-zipformer-en-20M-2023-02-17
# The card front matter is `license: apache-2.0`.
# Code (sherpa-onnx, icefall): Apache-2.0, permissive.
# Weights (that card): Apache-2.0, permissive.
# It is not downloaded unless FETCH_ZIPFORMER=1. Chunk timing for Zipformer
# is not measured: the decoder binary scores the whole file.
#
# Vosk code and both model zips are Apache-2.0, permissive.
# WAVs are written under horbm-poc/data/ab/ (gitignored). Nothing is committed.
# Nothing binds a port.
#
# Exit 0: both Vosk models printed transcript, WER, p95, and max.
# Exit 1: a model, the library, or a recognizer call failed.
# Exit 2: the three wavs could not be made. Nothing was measured.
# Exit 3: python3 is missing, or an argument was not understood.
set -eu
ROOT=$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)
cd "$ROOT"
AB="$ROOT/horbm-poc/data/ab"
mkdir -p "$AB"

if ! command -v python3 >/dev/null 2>&1; then
  echo "ab-vosk: python3 is required" >&2
  exit 3
fi

find_small() {
  if [ -n "${GALION_VOSK_SMALL:-}" ] && [ -f "$GALION_VOSK_SMALL/am/final.mdl" ]; then
    printf '%s\n' "$GALION_VOSK_SMALL"
    return 0
  fi
  for path in \
    "$ROOT/voice-stack/asr/weights/asr/vosk-model-small-en-us-0.15" \
    "$ROOT/horbm-poc/data/asr/vosk-model-small-en-us-0.15"
  do
    if [ -f "$path/am/final.mdl" ] && [ -f "$path/conf/model.conf" ]; then
      printf '%s\n' "$path"
      return 0
    fi
  done
  return 1
}

find_lgraph() {
  if [ -n "${GALION_VOSK_LGRAPH:-}" ] && [ -f "$GALION_VOSK_LGRAPH/am/final.mdl" ]; then
    printf '%s\n' "$GALION_VOSK_LGRAPH"
    return 0
  fi
  path="$ROOT/horbm-poc/data/asr/vosk-model-en-us-0.22-lgraph"
  if [ -f "$path/am/final.mdl" ] && [ -f "$path/conf/model.conf" ]; then
    printf '%s\n' "$path"
    return 0
  fi
  return 1
}

find_lib() {
  if [ -n "${GALION_VOSK_LIB:-}" ] && [ -f "$GALION_VOSK_LIB" ]; then
    printf '%s\n' "$GALION_VOSK_LIB"
    return 0
  fi
  for path in \
    "$ROOT/voice-stack/asr/weights/asr/libvosk/libvosk.so" \
    "$ROOT/horbm-poc/data/asr/libvosk/libvosk.so"
  do
    if [ -f "$path" ]; then
      printf '%s\n' "$path"
      return 0
    fi
  done
  printf '%s\n' "libvosk.so"
}

ensure_wavs() {
  missing=0
  for pair in \
    "how-are-you|how are you" \
    "whats-your-name|what's your name" \
    "where-is-the-kettle|where is the kettle"
  do
    name=${pair%%|*}
    if [ ! -f "$AB/$name.wav" ]; then
      missing=1
    fi
  done
  if [ "$missing" -eq 0 ]; then
    return 0
  fi
  echo "ab-vosk: synthesizing the three lines with m1-say (16 kHz). Not committed."
  for pair in \
    "how-are-you|how are you" \
    "whats-your-name|what's your name" \
    "where-is-the-kettle|where is the kettle"
  do
    name=${pair%%|*}
    text=${pair#*|}
    if [ -f "$AB/$name.wav" ]; then
      continue
    fi
    if ! cargo run --release --manifest-path "$ROOT/horbm-poc/Cargo.toml" -p m1-mouth --bin m1-say -- "$text" --wav "$AB/$name.wav"; then
      echo "ab-vosk: could not write $AB/$name.wav" >&2
      echo "ab-vosk: fetch the Piper voice first: sh horbm-poc/m1-mouth/scripts/fetch-voice.sh" >&2
      exit 2
    fi
  done
}

ensure_wavs

SMALL=$(find_small) || {
  echo "ab-vosk: small model not found. Run: bash voice-stack/asr/scripts/fetch-models.sh" >&2
  exit 1
}
LGRAPH=$(find_lgraph) || {
  echo "ab-vosk: lgraph model not found. Run: sh horbm-poc/scripts/fetch-vosk-lgraph.sh" >&2
  exit 1
}
LIB=$(find_lib)

export AB_DIR="$AB"
export AB_LIB="$LIB"
export AB_SMALL="$SMALL"
export AB_LGRAPH="$LGRAPH"

python3 - <<'PY'
import ctypes
import os
import sys
import wave
from array import array

ab = os.environ["AB_DIR"]
lib_path = os.environ["AB_LIB"]
models = [
    ("vosk-small", os.environ["AB_SMALL"]),
    ("vosk-lgraph", os.environ["AB_LGRAPH"]),
]
lines = [
    ("how-are-you.wav", "how are you"),
    ("whats-your-name.wav", "what's your name"),
    ("where-is-the-kettle.wav", "where is the kettle"),
]

def norm(text):
    out = []
    buf = []
    for ch in text.lower():
        if ch.isalnum() or ch in {"'", "-"}:
            buf.append(ch)
        elif buf:
            out.append("".join(buf))
            buf = []
    if buf:
        out.append("".join(buf))
    return out

def wer(ref, hyp):
    r = norm(ref)
    h = norm(hyp)
    n = len(r)
    m = len(h)
    if n == 0:
        return (0.0 if m == 0 else 1.0), m
    prev = list(range(m + 1))
    for i, rw in enumerate(r, 1):
        cur = [i]
        for j, hw in enumerate(h, 1):
            cost = 0 if rw == hw else 1
            cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + cost))
        prev = cur
    edits = prev[-1]
    return edits / n, edits

def percentile(samples, p):
    if not samples:
        return None
    import math
    ordered = sorted(samples)
    rank = max(1, min(len(ordered), math.ceil(p * len(ordered))))
    return ordered[rank - 1]

def read_wav(path):
    with wave.open(path, "rb") as wf:
        if wf.getnchannels() != 1 or wf.getsampwidth() != 2:
            sys.exit("ab-vosk: %s must be mono 16-bit" % path)
        if wf.getframerate() != 16000:
            sys.exit("ab-vosk: %s must be 16 kHz, got %s" % (path, wf.getframerate()))
        raw = wf.readframes(wf.getnframes())
    samples = array("h")
    samples.frombytes(raw)
    if sys.byteorder != "little":
        samples.byteswap()
    return samples

try:
    lib = ctypes.CDLL(lib_path)
except OSError as err:
    sys.exit("ab-vosk: could not load %s (%s)" % (lib_path, err))

lib.vosk_set_log_level.argtypes = [ctypes.c_int]
lib.vosk_set_log_level(0)
lib.vosk_model_new.argtypes = [ctypes.c_char_p]
lib.vosk_model_new.restype = ctypes.c_void_p
lib.vosk_model_free.argtypes = [ctypes.c_void_p]
lib.vosk_recognizer_new.argtypes = [ctypes.c_void_p, ctypes.c_float]
lib.vosk_recognizer_new.restype = ctypes.c_void_p
lib.vosk_recognizer_free.argtypes = [ctypes.c_void_p]
lib.vosk_recognizer_set_words.argtypes = [ctypes.c_void_p, ctypes.c_int]
lib.vosk_recognizer_accept_waveform_s.argtypes = [
    ctypes.c_void_p, ctypes.POINTER(ctypes.c_short), ctypes.c_int,
]
lib.vosk_recognizer_accept_waveform_s.restype = ctypes.c_int
lib.vosk_recognizer_final_result.argtypes = [ctypes.c_void_p]
lib.vosk_recognizer_final_result.restype = ctypes.c_char_p

def text_of(blob):
    if not blob:
        return ""
    raw = blob.decode("utf-8", "replace")
    key = '"text"'
    at = raw.find(key)
    if at < 0:
        return ""
    rest = raw[at + len(key):]
    colon = rest.find(":")
    if colon < 0:
        return ""
    rest = rest[colon + 1:].lstrip()
    if not rest.startswith('"'):
        return ""
    out = []
    i = 1
    while i < len(rest):
        ch = rest[i]
        if ch == "\\":
            if i + 1 < len(rest):
                out.append(rest[i + 1])
            i += 2
            continue
        if ch == '"':
            break
        out.append(ch)
        i += 1
    return "".join(out).strip()

def run_model(name, model_dir):
    model = lib.vosk_model_new(model_dir.encode())
    if not model:
        sys.exit("ab-vosk: vosk_model_new failed for %s" % model_dir)
    print("model=%s" % name)
    print("path=%s" % model_dir)
    try:
        for wav_name, ref in lines:
            rec = lib.vosk_recognizer_new(model, 16000.0)
            if not rec:
                sys.exit("ab-vosk: recognizer_new failed for %s" % name)
            lib.vosk_recognizer_set_words(rec, 0)
            samples = read_wav(os.path.join(ab, wav_name))
            times = []
            step = 1280  # 80 ms at 16 kHz
            import time
            for start in range(0, len(samples), step):
                chunk = samples[start:start + step]
                buf = (ctypes.c_short * len(chunk))(*chunk)
                t0 = time.perf_counter()
                rc = lib.vosk_recognizer_accept_waveform_s(rec, buf, len(chunk))
                times.append((time.perf_counter() - t0) * 1000.0)
                if rc < 0:
                    lib.vosk_recognizer_free(rec)
                    sys.exit("ab-vosk: accept_waveform_s failed")
            heard = text_of(lib.vosk_recognizer_final_result(rec))
            lib.vosk_recognizer_free(rec)
            score, edits = wer(ref, heard)
            p95 = percentile(times, 0.95)
            print("wav=%s" % wav_name)
            print("ref=%s" % ref)
            print("transcript=%s" % heard)
            print("wer=%.3f edits=%d" % (score, edits))
            print("accept_n=%d" % len(times))
            print("accept_p95_ms=%.3f" % p95)
            print("accept_max_ms=%.3f" % max(times))
    finally:
        lib.vosk_model_free(model)

for name, path in models:
    run_model(name, path)
print("vosk_ab=done")
PY

# Zipformer is optional. A missing model is not a Vosk failure.
ZIP_ROOT="$ROOT/horbm-poc/data/asr/sherpa-onnx-streaming-zipformer-en-20M-2023-02-17"
ZIP_URL="https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/sherpa-onnx-streaming-zipformer-en-20M-2023-02-17.tar.bz2"
echo "zipformer_license=Apache-2.0"
echo "zipformer_card=https://huggingface.co/csukuangfj/sherpa-onnx-streaming-zipformer-en-20M-2023-02-17"
echo "zipformer_code=Apache-2.0 permissive"
echo "zipformer_weights=Apache-2.0 permissive"
if [ "${FETCH_ZIPFORMER:-}" = "1" ] && [ ! -d "$ZIP_ROOT" ]; then
  echo "ab-vosk: fetching streaming zipformer 20M into gitignored data/asr/"
  mkdir -p "$ROOT/horbm-poc/data/asr"
  curl -fL --retry 3 -o "$ROOT/horbm-poc/data/asr/zipformer-20m.tar.bz2" "$ZIP_URL"
  tar -xjf "$ROOT/horbm-poc/data/asr/zipformer-20m.tar.bz2" -C "$ROOT/horbm-poc/data/asr"
  rm -f "$ROOT/horbm-poc/data/asr/zipformer-20m.tar.bz2"
fi
if [ ! -d "$ZIP_ROOT" ]; then
  echo "zipformer=skipped model not on disk. Set FETCH_ZIPFORMER=1 to download it."
  echo "zipformer_accept_p95_ms=not measured"
  exit 0
fi
ENC=$(find "$ZIP_ROOT" -name 'encoder*.onnx' ! -name '*int8*' | head -n 1)
DEC=$(find "$ZIP_ROOT" -name 'decoder*.onnx' ! -name '*int8*' | head -n 1)
JOI=$(find "$ZIP_ROOT" -name 'joiner*.onnx' ! -name '*int8*' | head -n 1)
TOK="$ZIP_ROOT/tokens.txt"
if [ -z "$ENC" ] || [ -z "$DEC" ] || [ -z "$JOI" ] || [ ! -f "$TOK" ]; then
  echo "zipformer=skipped model directory is incomplete"
  echo "zipformer_accept_p95_ms=not measured"
  exit 0
fi
if ! command -v sherpa-onnx-online-decode-files >/dev/null 2>&1; then
  echo "zipformer=skipped sherpa-onnx-online-decode-files is not on PATH"
  echo "zipformer_accept_p95_ms=not measured"
  exit 0
fi
for pair in \
  "how-are-you.wav|how are you" \
  "whats-your-name.wav|what's your name" \
  "where-is-the-kettle.wav|where is the kettle"
do
  wav=${pair%%|*}
  ref=${pair#*|}
  echo "model=zipformer-20m"
  echo "wav=$wav"
  echo "ref=$ref"
  heard=$(sherpa-onnx-online-decode-files \
    --tokens="$TOK" \
    --encoder="$ENC" \
    --decoder="$DEC" \
    --joiner="$JOI" \
    --num-threads=2 \
    --decoding-method=greedy_search \
    "$AB/$wav" 2>/dev/null | awk -F': ' '/^[[:space:]]*[A-Za-z0-9_.-]+\.wav/ {print $2}' | tail -n 1 || true)
  if [ -z "$heard" ]; then
    echo "transcript="
    echo "wer=not measured"
  else
    echo "transcript=$heard"
    python3 - "$ref" "$heard" <<'PY'
import sys
def norm(text):
    out, buf = [], []
    for ch in text.lower():
        if ch.isalnum() or ch in {"'", "-"}:
            buf.append(ch)
        elif buf:
            out.append("".join(buf)); buf = []
    if buf:
        out.append("".join(buf))
    return out
r, h = norm(sys.argv[1]), norm(sys.argv[2])
n, m = len(r), len(h)
if n == 0:
    print("wer=%.3f" % (0.0 if m == 0 else 1.0))
    raise SystemExit
prev = list(range(m + 1))
for i, rw in enumerate(r, 1):
    cur = [i]
    for j, hw in enumerate(h, 1):
        cost = 0 if rw == hw else 1
        cur.append(min(prev[j] + 1, cur[j - 1] + 1, prev[j - 1] + cost))
    prev = cur
print("wer=%.3f edits=%d" % (prev[-1] / n, prev[-1]))
PY
  fi
  echo "accept_p95_ms=not measured"
  echo "accept_max_ms=not measured"
done
exit 0
