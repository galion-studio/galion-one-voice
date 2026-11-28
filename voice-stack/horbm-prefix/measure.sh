#!/usr/bin/env bash
# One-shot build and measurement for the English HORBM prefix index.
# Research-only index output must not be committed.
set -euo pipefail

# rustc must not use the unwritable /var/cache/galion/tmp (or C:).
export TMPDIR="${HOME}/horbm-prefix-tmp"
export TMP="$TMPDIR"
export TEMP="$TMPDIR"
mkdir -p "$TMPDIR"
# Keep the build tree on the Linux filesystem, not C: and not /var/cache.
export CARGO_HOME="${HOME}/horbm-prefix-cargo"
export CARGO_TARGET_DIR="${HOME}/horbm-prefix-target"
mkdir -p "$CARGO_HOME" "$CARGO_TARGET_DIR"

ROOT=/mnt/g/galion/work/horbm-prefix
LOG="$ROOT/measure.log"
RESULTS_JSON="$ROOT/results.json"
RESULTS_MD="$ROOT/results.md"

export RUSTUP_HOME=/opt/galion/rustup
export CARGO_HOME=/home/galion/horbm-prefix-cargo
export CARGO_TARGET_DIR=/home/galion/horbm-prefix-target
export PATH="/opt/galion/rustup/toolchains/1.85.0-x86_64-unknown-linux-gnu/bin:${PATH}"

RAW=/mnt/g/galion/research-data/dialogue
INDEX="$ROOT/index"
KNOWLEDGE=/mnt/g/galion/horbm/knowledge
mkdir -p "$INDEX" "$CARGO_HOME" "$CARGO_TARGET_DIR"
cd "$ROOT"

fail() {
  local msg="$1"
  printf '%s\n' "$msg" | tee -a "$LOG" >&2
  python3 - "$RESULTS_JSON" "$RESULTS_MD" "$msg" "$LOG" <<'PYFAIL'
import json, sys, pathlib, time
js, md, msg, log = sys.argv[1:]
body = {"ok": False, "error": msg, "log": log, "finished_at": time.strftime("%Y-%m-%d %H:%M:%S %z")}
pathlib.Path(js).write_text(json.dumps(body, indent=2) + "\n", encoding="utf-8")
log_tail = ""
try:
    lines = pathlib.Path(log).read_text(encoding="utf-8", errors="replace").splitlines()
    log_tail = "\n".join(lines[-80:])
except Exception:
    pass
pathlib.Path(md).write_text(
    "# horbm-prefix measurement failed\n\n" + msg + "\n\n```\n" + log_tail + "\n```\n",
    encoding="utf-8",
)
PYFAIL
  exit 1
}

{
  echo "===== start $(date '+%Y-%m-%d %H:%M:%S %z') ====="
  echo "pwd=$(pwd)"
  command -v rustc
  rustc --version
  cargo --version
  rustc --version | grep -q '1.85.0' || fail "expected rustc 1.85.0, got $(rustc --version)"
} >>"$LOG" 2>&1 || fail "toolchain check failed"

export CARGO_TERM_COLOR=never

if ! cargo test --offline >>"$LOG" 2>&1; then
  cargo test >>"$LOG" 2>&1 || fail "cargo test failed"
fi

cargo clippy --all-targets --offline -- -D warnings >>"$LOG" 2>&1 \
  || cargo clippy --all-targets -- -D warnings >>"$LOG" 2>&1 \
  || fail "cargo clippy -D warnings failed"

cargo build --release --offline >>"$LOG" 2>&1 \
  || cargo build --release >>"$LOG" 2>&1 \
  || fail "cargo build --release failed"

BIN="$CARGO_TARGET_DIR/release"
"$BIN/build-index" "$RAW" "$INDEX" >"$INDEX/build-stats.json" 2>>"$LOG" \
  || fail "build-index failed"

"$BIN/measure-index" "$INDEX" "$KNOWLEDGE" >"$INDEX/MEASUREMENT.json" 2>>"$LOG" \
  || fail "measure-index failed"

python3 - "$ROOT" "$INDEX" "$RESULTS_JSON" "$RESULTS_MD" <<'PYOUT'
import json, pathlib, sys, time
root, index, out_js, out_md = map(pathlib.Path, sys.argv[1:])
stats = json.loads((index / "build-stats.json").read_text(encoding="utf-8"))
meas = json.loads((index / "MEASUREMENT.json").read_text(encoding="utf-8"))
report = {
    "ok": True,
    "finished_at": time.strftime("%Y-%m-%d %H:%M:%S %z"),
    "zone": "Europe/Zagreb",
    "paths": {
        "crate": str(root),
        "index_dir": str(index),
        "fst": str(index / "prefix.fst"),
        "meta": str(index / "meta.json"),
        "holdout": str(index / "holdout.jsonl"),
        "knowledge": "/mnt/g/galion/horbm/knowledge",
        "raw": "/mnt/g/galion/research-data/dialogue",
        "log": str(root / "measure.log"),
    },
    "build": stats,
    "measurement": meas,
    "covering_note": meas.get("covering_source"),
    "next_step": (
        "Do not load the research cards into the 1523-card truth pack. "
        "In the voice ear, on each AsrKind::Partial, call PrefixIndex::lookup "
        "and PrefixIndex::complete on the lowercase partial text. Use P(end of turn) "
        "to help the existing prosody scorer fire Yield earlier than the 640 ms hang. "
        "Feed a high-confidence completion only as a draft query into the covering "
        "lookup on G:\\galion\\horbm\\knowledge. If the margin is weak, wait for "
        "the ASR final or say I don't know. Keep the path CPU-only and in-process."
    ),
}
out_js.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")

def line_lat(block):
    if not isinstance(block, dict) or not block.get("n"):
        return "n/a"
    return (
        f"median {block.get('median_us')} µs, "
        f"p99 {block.get('p99_us')} µs, "
        f"max {block.get('max_us')} µs "
        f"(n={block.get('n')})"
    )

b = stats
m = meas
rss = m.get("rss_loaded_bytes")
rss_after = m.get("rss_after_bytes")
ex = m.get("examples") or []
e50 = m.get("e2e_frac_0_50") or {}
e75 = m.get("e2e_frac_0_75") or {}
md = []
md.append("# English HORBM prefix index — measurement")
md.append("")
md.append(f"Finished: {report['finished_at']} (Europe/Zagreb).")
md.append("")
md.append("Research-only. The built index and holdout text must not be committed.")
md.append("Index structure: `fst` crate by Andrew Gallant (BurntSushi), MIT/Unlicense.")
md.append("")
md.append("## Paths")
md.append("")
for k, v in report["paths"].items():
    md.append(f"- {k}: `{v}`")
md.append("")
md.append("## Build")
md.append("")
md.append(f"- train dialogues: {b.get('train_dialogues')}")
md.append(f"- train turns: {b.get('train_turns')}")
md.append(f"- holdout dialogues: {b.get('holdout_dialogues')} (5%)")
md.append(f"- holdout turns: {b.get('holdout_turns')}")
exs = b.get("extract") or {}
md.append(f"- extracted dialogues: {exs.get('dialogues')}, turns: {exs.get('turns')}")
md.append(f"- PersonaChat/ConvAI2 deduplicated: {exs.get('deduped_personachat')}")
md.append(f"- empty dialogues skipped: {exs.get('skipped_empty')}")
md.append(f"- prefixes kept: {b.get('prefixes_kept')}")
md.append(f"- next-word entries: {b.get('next_entries')}")
md.append(f"- min_count: {b.get('min_count')}")
md.append(f"- build time: {b.get('build_secs')} s")
md.append(f"- index file size: {b.get('fst_bytes')} bytes")
md.append("")
md.append("## Index measurements")
md.append("")
md.append(f"- load time: {m.get('load_secs')} s")
md.append(f"- RSS after load: {rss_after} bytes")
md.append(f"- RSS loaded (after − before): {rss} bytes")
md.append(f"- lookup latency: {line_lat(m.get('lookup_latency_ns'))}")
md.append(f"- next-word sample: {m.get('next_word_sample')} (known prefixes: {m.get('next_word_known')})")
md.append(f"- top-1 accuracy (among known): {m.get('top1_accuracy')} ({m.get('top1_among_known')}/{m.get('next_word_known')})")
md.append(f"- top-5 accuracy (among known): {m.get('top5_accuracy')} ({m.get('top5_among_known')}/{m.get('next_word_known')})")
md.append(f"- end-of-turn threshold: {m.get('eot_threshold')}")
md.append(f"- end-of-turn precision: {m.get('eot_precision')} (tp={m.get('eot_tp')}, fp={m.get('eot_fp')})")
md.append(f"- end-of-turn recall: {m.get('eot_recall')} (tp={m.get('eot_tp')}, fn={m.get('eot_fn')})")
md.append("")
md.append("## Example prefixes")
md.append("")
for e in ex:
    md.append(f"- prefix `{e.get('prefix')}`")
    md.append(f"  - true next: `{e.get('true_next')}`")
    md.append(f"  - top next: {', '.join(e.get('top_next') or [])}")
    md.append(f"  - P(end): {e.get('p_end')}")
    md.append(f"  - complete: `{e.get('complete')}`")
md.append("")
md.append("## End-to-end covering lookup")
md.append("")
md.append(f"- covering cards indexed: {m.get('covering_cards')}")
md.append(f"- method: {m.get('covering_source')}")
md.append("")
for label, block in (("50% of utterance", e50), ("75% of utterance", e75)):
    md.append(f"### {label}")
    md.append("")
    md.append(f"- sample: {block.get('sample')}")
    md.append(f"- prefix-guess latency: {line_lat(block.get('guess_latency_ns'))}")
    md.append(f"- covering-lookup latency on guessed sentence: {line_lat(block.get('covering_lookup_on_guess_latency_ns'))}")
    md.append(f"- guess equals true sentence: {block.get('guess_equals_truth')} ({block.get('guess_equals_truth_rate')})")
    md.append(f"- both miss: {block.get('both_miss')}")
    md.append(f"- both same card id: {block.get('both_same_id')}")
    md.append(f"- mismatch: {block.get('mismatch')}")
    md.append(f"- same result including both-miss: {block.get('same_card_including_both_miss_rate')}")
    md.append(f"- true-sentence covering hits: {block.get('truth_lookup_hits')}")
    md.append(f"- same id when the true sentence hit a card: {block.get('same_id_when_truth_hit')} ({block.get('same_id_when_truth_hit_rate')})")
    md.append("")
md.append("## Next step for AsrKind::Partial")
md.append("")
md.append(report["next_step"])
md.append("")
out_md.write_text("\n".join(md) + "\n", encoding="utf-8")
print("wrote", out_js)
print("wrote", out_md)
PYOUT

echo "===== done $(date '+%Y-%m-%d %H:%M:%S %z') =====" >>"$LOG"
