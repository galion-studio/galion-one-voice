//! Measure prefix-index quality, latency, and covering-lookup agreement.

use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use horbm_prefix::covering::CoveringIndex;
use horbm_prefix::extract::Dialogue;
use horbm_prefix::index::PrefixIndex;
use horbm_prefix::normalize::normalize_words;
use horbm_prefix::{DEFAULT_INDEX_DIR, DEFAULT_KNOWLEDGE_DIR};

const EOT_THRESHOLD: f64 = 0.5;
const TOP_K: usize = 5;
const SAMPLE: usize = 10_000;
const MAX_EXTRA: usize = 16;

fn main() -> ExitCode {
    let index_dir = env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_INDEX_DIR));
    let knowledge = env::args()
        .nth(2)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(DEFAULT_KNOWLEDGE_DIR));

    let rss_before = vm_rss_bytes();
    let loaded = Instant::now();
    let index = match PrefixIndex::load(&index_dir) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("load index: {e}");
            return ExitCode::from(1);
        }
    };
    let load_secs = loaded.elapsed().as_secs_f64();
    let rss_after = vm_rss_bytes();
    let fst_bytes = std::fs::metadata(index_dir.join("prefix.fst"))
        .map(|m| m.len())
        .unwrap_or(0);

    let holdout = match read_holdout(&index_dir.join("holdout.jsonl")) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("holdout: {e}");
            return ExitCode::from(1);
        }
    };

    let mut mid: Vec<Sample> = Vec::new();
    let mut all_pref: Vec<Sample> = Vec::new();
    for d in &holdout {
        for turn in &d.turns {
            let words = normalize_words(turn);
            if words.is_empty() {
                continue;
            }
            for i in 1..=words.len() {
                let prefix = words[..i].join(" ");
                let next = if i < words.len() {
                    Some(words[i].clone())
                } else {
                    None
                };
                let s = Sample { prefix, next };
                if s.next.is_some() {
                    mid.push(s.clone());
                }
                all_pref.push(s);
            }
        }
    }

    let mut seed = 0xC0FF_EE00_D15C_AFE5;
    shuffle(&mut mid, &mut seed);
    shuffle(&mut all_pref, &mut seed);
    let mid_n = mid.len().min(SAMPLE);
    let all_n = all_pref.len().min(SAMPLE);
    let mid_s = &mid[..mid_n];
    let all_s = &all_pref[..all_n];

    // Warm up.
    for s in mid_s.iter().take(64) {
        let _ = index.lookup(&s.prefix, TOP_K);
    }

    let mut top1 = 0u64;
    let mut top5 = 0u64;
    let mut known = 0u64;
    for s in mid_s {
        let hit = index.lookup(&s.prefix, TOP_K);
        if hit.total == 0 {
            continue;
        }
        known += 1;
        let truth = s.next.as_deref().unwrap();
        if hit.next.first().is_some_and(|c| c.word == truth) {
            top1 += 1;
        }
        if hit.next.iter().any(|c| c.word == truth) {
            top5 += 1;
        }
    }

    let mut tp = 0u64;
    let mut fp = 0u64;
    let mut fn_ = 0u64;
    for s in all_s {
        let hit = index.lookup(&s.prefix, 1);
        let pred_end = hit.total > 0 && hit.p_end >= EOT_THRESHOLD;
        let true_end = s.next.is_none();
        match (pred_end, true_end) {
            (true, true) => tp += 1,
            (true, false) => fp += 1,
            (false, true) => fn_ += 1,
            (false, false) => {}
        }
    }
    let prec = ratio(tp, tp + fp);
    let rec = ratio(tp, tp + fn_);

    let mut times_ns: Vec<u128> = Vec::with_capacity(all_n);
    for s in all_s {
        let t = Instant::now();
        let _ = index.lookup(&s.prefix, TOP_K);
        times_ns.push(t.elapsed().as_nanos());
    }
    let lookup_lat = percentiles(&mut times_ns);

    // Examples from held-out mid prefixes that the index knows.
    let mut examples = Vec::new();
    for s in mid_s {
        if examples.len() >= 8 {
            break;
        }
        let hit = index.lookup(&s.prefix, 5);
        if hit.total == 0 || s.prefix.split(' ').count() < 2 {
            continue;
        }
        let guessed = index.complete(&s.prefix, MAX_EXTRA, EOT_THRESHOLD);
        examples.push(serde_json::json!({
            "prefix": s.prefix,
            "true_next": s.next,
            "top_next": hit.next.iter().map(|c| format!("{}:{}", c.word, c.count)).collect::<Vec<_>>(),
            "p_end": hit.p_end,
            "complete": guessed,
        }));
    }

    eprintln!("loading covering cards from {} (read only)", knowledge.display());
    let cards = match CoveringIndex::load(&knowledge) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("covering load: {e}");
            return ExitCode::from(1);
        }
    };
    eprintln!("covering cards indexed: {}", cards.len());

    let e2e_50 = e2e(&index, &cards, &holdout, 0.50, &mut seed);
    let e2e_75 = e2e(&index, &cards, &holdout, 0.75, &mut seed);

    let report = serde_json::json!({
        "index_dir": index_dir.display().to_string(),
        "fst_bytes": fst_bytes,
        "load_secs": load_secs,
        "rss_before_bytes": rss_before,
        "rss_after_bytes": rss_after,
        "rss_loaded_bytes": rss_after.and_then(|a| rss_before.map(|b| a.saturating_sub(b))),
        "holdout_dialogues": holdout.len(),
        "held_out_mid_prefixes_available": mid.len(),
        "held_out_all_prefixes_available": all_pref.len(),
        "next_word_sample": mid_n,
        "next_word_known": known,
        "top1_among_known": top1,
        "top5_among_known": top5,
        "top1_accuracy": ratio(top1, known),
        "top5_accuracy": ratio(top5, known),
        "eot_threshold": EOT_THRESHOLD,
        "eot_sample": all_n,
        "eot_tp": tp,
        "eot_fp": fp,
        "eot_fn": fn_,
        "eot_precision": prec,
        "eot_recall": rec,
        "lookup_latency_ns": lookup_lat,
        "examples": examples,
        "covering_cards": cards.len(),
        "covering_source": "reimplemented from horbm cards.rs at 021e4d17; not a path dep on main",
        "e2e_frac_0_50": e2e_50,
        "e2e_frac_0_75": e2e_75,
    });
    let text = serde_json::to_string_pretty(&report).unwrap();
    println!("{text}");
    let out = index_dir.join("MEASUREMENT.json");
    if let Err(e) = std::fs::write(&out, &text) {
        eprintln!("write {}: {e}", out.display());
    } else {
        eprintln!("wrote {}", out.display());
    }
    ExitCode::SUCCESS
}

#[derive(Clone)]
struct Sample {
    prefix: String,
    next: Option<String>,
}

fn e2e(
    index: &PrefixIndex,
    cards: &CoveringIndex,
    holdout: &[Dialogue],
    frac: f64,
    seed: &mut u64,
) -> serde_json::Value {
    let mut rows: Vec<(String, String)> = Vec::new();
    for d in holdout {
        for turn in &d.turns {
            let words = normalize_words(turn);
            if words.len() < 2 {
                continue;
            }
            let mut k = ((words.len() as f64) * frac).floor() as usize;
            if k < 1 {
                k = 1;
            }
            if k >= words.len() {
                k = words.len() - 1;
            }
            let prefix = words[..k].join(" ");
            let truth = words.join(" ");
            rows.push((prefix, truth));
        }
    }
    shuffle(&mut rows, seed);
    let n = rows.len().min(SAMPLE);
    let rows = &rows[..n];
    for (p, _) in rows.iter().take(32) {
        let _ = index.complete(p, MAX_EXTRA, EOT_THRESHOLD);
    }
    let mut guess_ns = Vec::with_capacity(n);
    let mut cover_ns = Vec::with_capacity(n);
    let mut both_miss = 0u64;
    let mut both_same_id = 0u64;
    let mut mismatch = 0u64;
    let mut truth_hits = 0u64;
    let mut same_when_truth_hit = 0u64;
    let mut guess_equals_truth = 0u64;
    for (prefix, truth) in rows {
        let t0 = Instant::now();
        let guessed = index.complete(prefix, MAX_EXTRA, EOT_THRESHOLD);
        guess_ns.push(t0.elapsed().as_nanos());
        if guessed == *truth {
            guess_equals_truth += 1;
        }
        let t1 = Instant::now();
        let g_hit = cards.lookup(&guessed);
        cover_ns.push(t1.elapsed().as_nanos());
        let truth_hit = cards.lookup(truth);
        if truth_hit.is_some() {
            truth_hits += 1;
        }
        match (g_hit.as_ref().map(|h| h.id.as_str()), truth_hit.as_ref().map(|h| h.id.as_str())) {
            (None, None) => both_miss += 1,
            (Some(a), Some(b)) if a == b => {
                both_same_id += 1;
                if truth_hit.is_some() {
                    same_when_truth_hit += 1;
                }
            }
            _ => {
                mismatch += 1;
            }
        }
    }
    serde_json::json!({
        "frac": frac,
        "sample": n,
        "available": rows.len(),
        "guess_equals_truth": guess_equals_truth,
        "guess_equals_truth_rate": ratio(guess_equals_truth, n as u64),
        "guess_latency_ns": percentiles(&mut guess_ns),
        "covering_lookup_on_guess_latency_ns": percentiles(&mut cover_ns),
        "both_miss": both_miss,
        "both_same_id": both_same_id,
        "mismatch": mismatch,
        "same_card_including_both_miss_rate": ratio(both_miss + both_same_id, n as u64),
        "truth_lookup_hits": truth_hits,
        "same_id_when_truth_hit": same_when_truth_hit,
        "same_id_when_truth_hit_rate": ratio(same_when_truth_hit, truth_hits),
    })
}

fn read_holdout(path: &Path) -> Result<Vec<Dialogue>, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = Vec::new();
    for line in BufReader::new(file).lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.is_empty() {
            continue;
        }
        out.push(serde_json::from_str(&line).map_err(|e| format!("{}: {e}", path.display()))?);
    }
    Ok(out)
}

fn ratio(num: u64, den: u64) -> f64 {
    if den == 0 {
        0.0
    } else {
        num as f64 / den as f64
    }
}

fn percentiles(ns: &mut [u128]) -> serde_json::Value {
    if ns.is_empty() {
        return serde_json::json!({ "n": 0 });
    }
    ns.sort_unstable();
    let n = ns.len();
    serde_json::json!({
        "n": n,
        "median_ns": ns[n / 2],
        "p99_ns": ns[((n - 1) * 99) / 100],
        "max_ns": ns[n - 1],
        "median_us": ns[n / 2] as f64 / 1000.0,
        "p99_us": ns[((n - 1) * 99) / 100] as f64 / 1000.0,
        "max_us": ns[n - 1] as f64 / 1000.0,
    })
}

fn shuffle<T>(items: &mut [T], seed: &mut u64) {
    if items.len() < 2 {
        return;
    }
    for i in (1..items.len()).rev() {
        let j = (next_rng(seed) as usize) % (i + 1);
        items.swap(i, j);
    }
}

fn next_rng(seed: &mut u64) -> u64 {
    let mut x = *seed;
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    *seed = x;
    x
}

fn vm_rss_bytes() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb.saturating_mul(1024));
        }
    }
    None
}
