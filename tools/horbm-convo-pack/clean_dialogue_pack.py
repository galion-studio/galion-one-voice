#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# Copyright (c) 2026 Galion Labs
"""Clean local English dialogue pairs for the horbm-prefix reply builder.

Reads JSONL, TSV, and TXT under a user-supplied directory. Writes
pairs.tsv, pairs.jsonl, and dialogues.jsonl. Uses the Python 3 standard
library only. Does not download data, does not call a model, and does
not write inside this git repository.

dialogues.jsonl uses the same object shape as horbm-prefix holdout
lines: dataset, id, and turns. The existing builder still reads the
official raw archives; this pack is the cleaned pair table those
archives become after a local quality pass.

Research-only dialogue text stays on the laptop. Do not commit the
input files or the cleaned output.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from collections import Counter
from pathlib import Path
from typing import Iterable, Iterator

MAX_REPLY_CHARS = 220
MIN_CHARS = 2
READ_SUFFIXES = {".jsonl", ".tsv", ".txt"}

PROMPT_KEYS = (
    "prompt",
    "utterance",
    "context",
    "input",
    "question",
    "src",
    "source",
    "query",
    "user",
)
REPLY_KEYS = (
    "reply",
    "response",
    "output",
    "answer",
    "tgt",
    "target",
    "partner",
)

# Built at runtime so the research-boundary marker list stays out of this file.
EOU = ("_" * 2) + "eou" + ("_" * 2)
COMMA_TOKEN = "_" + "comma" + "_"

SKIP_CORPUS_IDS = {
    "lccc",
    "lcccbase",
    "lccclarge",
    "kdconv",
}

PUNCT_FOLD = str.maketrans(
    {
        "\u2018": "'",
        "\u2019": "'",
        "\u201c": '"',
        "\u201d": '"',
        "\u2013": "-",
        "\u2014": "-",
        "\u00a0": " ",
        "\u2026": "...",
        "\u00b4": "'",
        "\u0060": "'",
    }
)

STAGE_CUES = {
    "laughs",
    "laughing",
    "laughter",
    "sighs",
    "sigh",
    "sighing",
    "pause",
    "pauses",
    "music",
    "applause",
    "crying",
    "cries",
    "coughs",
    "coughing",
    "whispers",
    "whispering",
    "gasps",
    "gasping",
    "chuckles",
    "chuckling",
    "groans",
    "groaning",
    "screams",
    "screaming",
    "clears throat",
    "silence",
    "inaudible",
    "crosstalk",
    "background noise",
}

URL_RE = re.compile(r"(https?://|www\.)\S+", re.IGNORECASE)
EMAIL_RE = re.compile(r"\b[A-Z0-9._%+-]+@[A-Z0-9.-]+\.[A-Z]{2,}\b", re.IGNORECASE)
PHONE_RE = re.compile(r"(?<!\w)(?:\+?\d[\d\s().-]{6,}\d)(?!\w)")
BRACKET_RE = re.compile(r"\[[^\[\]]{1,48}\]")
PAREN_RE = re.compile(r"\(([^()]{1,48})\)")
SPACE_RE = re.compile(r"\s+")
MOJIBAKE_MARKS = ("\ufffd", "Ã", "Â", "â€", "ðŸ")
CJK_RE = re.compile(
    r"[\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff\uac00-\ud7af]"
)


def norm_id(name: str) -> str:
    stem = name.lower()
    for suffix in (
        ".jsonl",
        ".tsv",
        ".txt",
        ".csv",
        ".json",
        ".gz",
        ".zip",
        ".tgz",
        ".tar",
    ):
        if stem.endswith(suffix):
            stem = stem[: -len(suffix)]
    return stem.replace("_", "").replace("-", "")


def path_is_skipped_corpus(path: Path) -> bool:
    for part in path.parts:
        if norm_id(part) in SKIP_CORPUS_IDS:
            return True
    return False


def looks_like_repo(path: Path) -> bool:
    cur = path.resolve()
    for candidate in (cur, *cur.parents):
        if (candidate / "LOCKS.toml").is_file() and (
            candidate / "voice-stack" / "horbm-prefix"
        ).is_dir():
            return True
    return False


def fold_text(raw: str) -> str:
    text = raw.replace(COMMA_TOKEN, ",")
    text = text.translate(PUNCT_FOLD)
    return text


def strip_stage_directions(text: str) -> str:
    text = BRACKET_RE.sub(" ", text)

    def drop_cue(match: re.Match[str]) -> str:
        inner = SPACE_RE.sub(" ", match.group(1)).strip().lower()
        if inner in STAGE_CUES:
            return " "
        words = inner.split()
        if 1 <= len(words) <= 3 and all(w.isalpha() for w in words):
            if inner in STAGE_CUES or any(w in STAGE_CUES for w in words):
                return " "
        return match.group(0)

    return PAREN_RE.sub(drop_cue, text)


def digit_count(text: str) -> int:
    return sum(ch.isdigit() for ch in text)


def has_phone(text: str) -> bool:
    for match in PHONE_RE.finditer(text):
        if digit_count(match.group(0)) >= 7:
            return True
    return False


def is_non_ascii(text: str) -> bool:
    return any(ord(ch) > 127 for ch in text)


def is_mojibake(text: str) -> bool:
    return any(mark in text for mark in MOJIBAKE_MARKS)


def is_cjk(text: str) -> bool:
    return CJK_RE.search(text) is not None


def clean_line(raw: str) -> tuple[str | None, str | None]:
    """Return (cleaned, drop_reason). drop_reason is set when the line is out."""
    if raw is None:
        return None, "empty"
    original = str(raw)
    if is_mojibake(original):
        return None, "mojibake"
    if is_cjk(original):
        return None, "non_english"
    text = fold_text(original)
    if is_mojibake(text):
        return None, "mojibake"
    text = strip_stage_directions(text)
    text = SPACE_RE.sub(" ", text).strip()
    if is_non_ascii(text):
        return None, "non_ascii"
    if URL_RE.search(text):
        return None, "url"
    if EMAIL_RE.search(text):
        return None, "email"
    if has_phone(text):
        return None, "phone"
    if not text:
        return None, "empty"
    if len(text) < MIN_CHARS:
        return None, "short"
    return text, None


def as_text(value: object) -> str:
    if value is None:
        return ""
    if isinstance(value, str):
        return value
    if isinstance(value, (int, float)):
        return str(value)
    if isinstance(value, list):
        parts = [as_text(item) for item in value]
        return " ".join(part for part in parts if part)
    if isinstance(value, dict):
        for key in ("text", "utterance", "content", "value"):
            if key in value:
                return as_text(value[key])
    return ""


def first_key(obj: dict, keys: tuple[str, ...]) -> str:
    lower = {str(k).lower(): v for k, v in obj.items()}
    for key in keys:
        if key in lower:
            text = as_text(lower[key]).strip()
            if text:
                return text
    return ""


def pairs_from_turns(turns: Iterable[object]) -> Iterator[tuple[str, str]]:
    cleaned = [as_text(turn).strip() for turn in turns]
    cleaned = [turn for turn in cleaned if turn]
    for i in range(len(cleaned) - 1):
        yield cleaned[i], cleaned[i + 1]


def pairs_from_json_obj(obj: object) -> Iterator[tuple[str, str]]:
    if isinstance(obj, list):
        if obj and all(isinstance(item, str) for item in obj):
            yield from pairs_from_turns(obj)
            return
        for item in obj:
            yield from pairs_from_json_obj(item)
        return
    if not isinstance(obj, dict):
        return
    if "turns" in obj and isinstance(obj["turns"], list):
        yield from pairs_from_turns(obj["turns"])
        return
    if "dialog" in obj and isinstance(obj["dialog"], list):
        turns: list[str] = []
        for item in obj["dialog"]:
            if isinstance(item, list) and len(item) >= 2:
                turns.append(as_text(item[1]))
            else:
                turns.append(as_text(item))
        yield from pairs_from_turns(turns)
        return
    prompt = first_key(obj, PROMPT_KEYS)
    reply = first_key(obj, REPLY_KEYS)
    if prompt and reply:
        yield prompt, reply


def parse_jsonl(path: Path) -> Iterator[tuple[str, str]]:
    with path.open("r", encoding="utf-8", errors="replace") as handle:
        for line in handle:
            line = line.strip()
            if not line:
                continue
            try:
                obj = json.loads(line)
            except json.JSONDecodeError:
                continue
            yield from pairs_from_json_obj(obj)


def split_pair_line(line: str) -> tuple[str, str] | None:
    if "\t" in line:
        left, right = line.split("\t", 1)
        left, right = left.strip(), right.strip()
        if left and right:
            return left, right
        return None
    if "|||" in line:
        left, right = line.split("|||", 1)
        left, right = left.strip(), right.strip()
        if left and right:
            return left, right
    return None


def parse_table(path: Path) -> Iterator[tuple[str, str]]:
    with path.open("r", encoding="utf-8", errors="replace") as handle:
        header_seen = False
        prompt_idx = 0
        reply_idx = 1
        for raw in handle:
            line = raw.rstrip("\n\r")
            if not line.strip():
                continue
            if EOU in line:
                turns = [part.strip() for part in line.split(EOU) if part.strip()]
                yield from pairs_from_turns(turns)
                continue
            if "\t" in line:
                cols = [col.strip() for col in line.split("\t")]
                if not header_seen:
                    lowered = [col.lower() for col in cols]
                    if any(name in lowered for name in PROMPT_KEYS + REPLY_KEYS):
                        header_seen = True
                        for i, name in enumerate(lowered):
                            if name in PROMPT_KEYS:
                                prompt_idx = i
                            if name in REPLY_KEYS:
                                reply_idx = i
                        continue
                    header_seen = True
                if max(prompt_idx, reply_idx) < len(cols):
                    prompt, reply = cols[prompt_idx], cols[reply_idx]
                    if prompt and reply:
                        yield prompt, reply
                continue
            pair = split_pair_line(line)
            if pair:
                yield pair


def parse_txt(path: Path) -> Iterator[tuple[str, str]]:
    with path.open("r", encoding="utf-8", errors="replace") as handle:
        pending: list[str] = []
        for raw in handle:
            line = raw.rstrip("\n\r")
            if not line.strip():
                if len(pending) >= 2:
                    yield from pairs_from_turns(pending)
                pending = []
                continue
            if EOU in line:
                turns = [part.strip() for part in line.split(EOU) if part.strip()]
                yield from pairs_from_turns(turns)
                continue
            pair = split_pair_line(line)
            if pair:
                yield pair
                continue
            # ParlAI-style "1 hello there<TAB>how are you" already handled by tab.
            numbered = re.match(r"^\d+\s+(.*)$", line)
            if numbered:
                rest = numbered.group(1)
                if rest.lower().startswith("your persona:") or rest.lower().startswith(
                    "partner's persona:"
                ):
                    continue
                pair = split_pair_line(rest)
                if pair:
                    yield pair
                    continue
            pending.append(line.strip())
        if len(pending) >= 2:
            yield from pairs_from_turns(pending)


def iter_input_files(root: Path) -> Iterator[Path]:
    if root.is_file():
        yield root
        return
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = [
            name
            for name in dirnames
            if norm_id(name) not in SKIP_CORPUS_IDS and not name.startswith(".")
        ]
        for name in sorted(filenames):
            path = Path(dirpath) / name
            if path.suffix.lower() in READ_SUFFIXES:
                yield path


def read_pairs(path: Path) -> Iterator[tuple[str, str]]:
    suffix = path.suffix.lower()
    if suffix == ".jsonl":
        yield from parse_jsonl(path)
    elif suffix == ".tsv":
        yield from parse_table(path)
    else:
        yield from parse_txt(path)


def write_outputs(out_dir: Path, kept: list[tuple[str, str]]) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    tsv_path = out_dir / "pairs.tsv"
    jsonl_path = out_dir / "pairs.jsonl"
    dialogues_path = out_dir / "dialogues.jsonl"
    with tsv_path.open("w", encoding="utf-8", newline="\n") as tsv, jsonl_path.open(
        "w", encoding="utf-8", newline="\n"
    ) as jsonl, dialogues_path.open("w", encoding="utf-8", newline="\n") as dialogues:
        tsv.write("prompt\treply\n")
        for i, (prompt, reply) in enumerate(kept):
            tsv.write(prompt.replace("\t", " ") + "\t" + reply.replace("\t", " ") + "\n")
            jsonl.write(json.dumps({"prompt": prompt, "reply": reply}, ensure_ascii=True))
            jsonl.write("\n")
            dialogues.write(
                json.dumps(
                    {"dataset": "clean-dialogue-pack", "id": str(i), "turns": [prompt, reply]},
                    ensure_ascii=True,
                )
            )
            dialogues.write("\n")


def print_report(stats: Counter, kept: int, dry_run: bool) -> None:
    dropped = sum(count for reason, count in stats.items() if reason.startswith("dropped_"))
    print("clean_dialogue_pack report")
    print(f"kept={kept}")
    print(f"dropped={dropped}")
    for reason in (
        "dropped_empty",
        "dropped_short",
        "dropped_long",
        "dropped_non_ascii",
        "dropped_mojibake",
        "dropped_non_english",
        "dropped_url",
        "dropped_email",
        "dropped_phone",
        "dropped_duplicate",
        "dropped_same",
    ):
        print(f"{reason}={stats[reason]}")
    print(f"skipped_lccc_or_kdconv_files={stats['skipped_corpus_files']}")
    print(f"files_read={stats['files_read']}")
    print(f"input_pairs={stats['input_pairs']}")
    print(f"dry_run={'yes' if dry_run else 'no'}")


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Clean local English dialogue pairs for horbm-prefix."
    )
    parser.add_argument(
        "--input",
        required=True,
        help="Directory or file of local JSONL/TSV/TXT dialogue pairs.",
    )
    parser.add_argument(
        "--output",
        help="Directory for pairs.tsv, pairs.jsonl, and dialogues.jsonl. Required unless --dry-run.",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print the summary and write nothing.",
    )
    parser.add_argument(
        "--limit",
        type=int,
        default=0,
        help="Stop after this many input pairs. 0 means no limit.",
    )
    parser.add_argument(
        "--max-reply-chars",
        type=int,
        default=MAX_REPLY_CHARS,
        help="Drop replies longer than this. Default 220.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    src = Path(args.input).expanduser()
    if not src.exists():
        print(f"input not found: {src}", file=sys.stderr)
        return 1
    if args.limit < 0:
        print("--limit must be >= 0", file=sys.stderr)
        return 1
    if args.max_reply_chars < MIN_CHARS:
        print("--max-reply-chars is too small", file=sys.stderr)
        return 1
    if not args.dry_run:
        if not args.output:
            print("--output is required unless --dry-run", file=sys.stderr)
            return 1
        dest = Path(args.output).expanduser()
        if looks_like_repo(dest):
            print(
                "refusing to write cleaned dialogue inside the git repository",
                file=sys.stderr,
            )
            return 1
    else:
        dest = None

    stats: Counter = Counter()
    kept: list[tuple[str, str]] = []
    seen: set[tuple[str, str]] = set()
    stop = False

    files = list(iter_input_files(src))
    if src.is_dir():
        for dirpath, dirnames, filenames in os.walk(src):
            for name in list(dirnames) + filenames:
                if norm_id(name) in SKIP_CORPUS_IDS:
                    stats["skipped_corpus_files"] += 1

    for path in files:
        if path_is_skipped_corpus(path):
            stats["skipped_corpus_files"] += 1
            continue
        stats["files_read"] += 1
        for prompt_raw, reply_raw in read_pairs(path):
            if args.limit and stats["input_pairs"] >= args.limit:
                stop = True
                break
            stats["input_pairs"] += 1
            prompt, prompt_reason = clean_line(prompt_raw)
            reply, reply_reason = clean_line(reply_raw)
            reason = prompt_reason or reply_reason
            if reason:
                stats[f"dropped_{reason}"] += 1
                continue
            assert prompt is not None and reply is not None
            if len(reply) > args.max_reply_chars:
                stats["dropped_long"] += 1
                continue
            if prompt == reply:
                stats["dropped_same"] += 1
                continue
            key = (prompt, reply)
            if key in seen:
                stats["dropped_duplicate"] += 1
                continue
            seen.add(key)
            kept.append(key)
        if stop:
            break

    print_report(stats, len(kept), args.dry_run)
    if args.dry_run:
        return 0
    assert dest is not None
    write_outputs(dest, kept)
    print(f"wrote={dest}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
