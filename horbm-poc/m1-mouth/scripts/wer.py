#!/usr/bin/env python3
"""Word error rate of m1-say --bench WAVs through Vosk small English, CPU.

Reads bench.json written by `m1-say --bench`. Resamples each WAV to 16 kHz
mono with ffmpeg. The bench already writes 16 kHz, and ffmpeg is still run
so the score matches the S2 script. WER is total Levenshtein edits over
total reference words, after lowercasing and dropping punctuation.
Prints one JSON object.
"""

import json
import subprocess
import sys
import tempfile
import wave
from pathlib import Path


def norm(text: str) -> list[str]:
    out = []
    word = []
    for ch in text.lower():
        if ch.isascii() and ch.isalnum() or ch == "'":
            word.append(ch)
        else:
            if word:
                out.append("".join(word))
                word = []
    if word:
        out.append("".join(word))
    return out


def edits(ref: list[str], hyp: list[str]) -> int:
    n, m = len(ref), len(hyp)
    row = list(range(m + 1))
    for i in range(1, n + 1):
        prev, row[0] = row[0], i
        for j in range(1, m + 1):
            cur = row[j]
            if ref[i - 1] == hyp[j - 1]:
                row[j] = prev
            else:
                row[j] = 1 + min(prev, row[j], row[j - 1])
            prev = cur
    return row[m]


def transcribe(model_path: Path, wav16: Path) -> str:
    from vosk import KaldiRecognizer, Model

    model = transcribe.model
    if model is None:
        model = Model(str(model_path))
        transcribe.model = model
    with wave.open(str(wav16)) as wf:
        rec = KaldiRecognizer(model, wf.getframerate())
        while True:
            data = wf.readframes(4000)
            if not data:
                break
            rec.AcceptWaveform(data)
        result = json.loads(rec.FinalResult())
    return result.get("text", "")


transcribe.model = None


def to_16k(src: Path, dest: Path) -> None:
    subprocess.run(
        [
            "ffmpeg",
            "-y",
            "-loglevel",
            "error",
            "-i",
            str(src),
            "-ac",
            "1",
            "-ar",
            "16000",
            str(dest),
        ],
        check=True,
    )


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: wer.py BENCH_DIR", file=sys.stderr)
        return 2
    bench_dir = Path(sys.argv[1])
    summary = json.loads((bench_dir / "bench.json").read_text())
    data = Path(__file__).resolve().parent.parent.parent / "data"
    model = data / "asr" / "vosk-model-small-en-us-0.15"
    if not model.is_dir():
        print(json.dumps({"wer": None, "note": "not measured", "reason": f"missing {model}"}))
        return 1
    rows = []
    edit_sum = 0
    word_sum = 0
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        for sent in summary["sentences"]:
            src = bench_dir / sent["wav"]
            wav16 = tmp_path / f"{sent['id']}.wav"
            to_16k(src, wav16)
            hyp = transcribe(model, wav16)
            ref_w = norm(sent["text"])
            hyp_w = norm(hyp)
            nedit = edits(ref_w, hyp_w)
            edit_sum += nedit
            word_sum += len(ref_w)
            rows.append(
                {
                    "id": sent["id"],
                    "ref": sent["text"],
                    "hyp": hyp,
                    "edits": nedit,
                    "words": len(ref_w),
                }
            )
    wer = None if word_sum == 0 else edit_sum / word_sum
    print(
        json.dumps(
            {
                "asr": "vosk-model-small-en-us-0.15",
                "wer": wer,
                "edits": edit_sum,
                "ref_words": word_sum,
                "sentences": rows,
            },
            indent=2,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
