//! Count next words and turn-final events, prune rares, write an FST map.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::time::Instant;

use fst::MapBuilder;
use serde::Serialize;

use crate::extract::{Dialogue, ExtractStats};
use crate::is_holdout;
use crate::normalize::normalize_words;

/// Drop a next-word or a whole prefix when its count is below this.
pub const MIN_COUNT: u64 = 2;

/// Unit separator between a prefix and the next word in an FST key.
pub const SEP: u8 = 0x1F;

#[derive(Clone, Debug, Default, Serialize)]
pub struct BuildStats {
    pub extract: ExtractStats,
    pub train_dialogues: u64,
    pub train_turns: u64,
    pub holdout_dialogues: u64,
    pub holdout_turns: u64,
    pub prefixes_kept: u64,
    pub next_entries: u64,
    pub min_count: u64,
    pub build_secs: f64,
    pub fst_bytes: u64,
}

#[derive(Default)]
struct PrefixAcc {
    next: HashMap<String, u64>,
    end: u64,
}

/// Accumulates train counts and writes `prefix.fst` plus `meta.json`.
pub struct PrefixBuilder {
    acc: HashMap<String, PrefixAcc>,
}

impl PrefixBuilder {
    pub fn new() -> Self {
        Self {
            acc: HashMap::new(),
        }
    }

    /// Add one normalised turn (already split into words).
    ///
    /// After the prefix `words[..i]`, the next event is `words[i]`, or
    /// end-of-turn when `i == words.len()`.
    pub fn add_turn(&mut self, words: &[String]) {
        if words.is_empty() {
            return;
        }
        for i in 0..=words.len() {
            let prefix = words[..i].join(" ");
            let slot = self.acc.entry(prefix).or_default();
            if i == words.len() {
                slot.end += 1;
            } else {
                *slot.next.entry(words[i].clone()).or_insert(0) += 1;
            }
        }
    }

    /// Walk English dialogues, hold out 5%, prune, and write the index.
    pub fn build_from_dialogues(
        dialogues: Vec<Dialogue>,
        extract: ExtractStats,
        index_dir: &Path,
    ) -> Result<(BuildStats, Vec<Dialogue>), String> {
        let started = Instant::now();
        let mut train = Self::new();
        let mut holdout = Vec::new();
        let mut stats = BuildStats {
            extract,
            min_count: MIN_COUNT,
            ..BuildStats::default()
        };
        for d in dialogues {
            if is_holdout(&d.dataset, &d.id) {
                stats.holdout_dialogues += 1;
                stats.holdout_turns += d.turns.len() as u64;
                holdout.push(d);
            } else {
                stats.train_dialogues += 1;
                stats.train_turns += d.turns.len() as u64;
                for turn in &d.turns {
                    train.add_turn(&normalize_words(turn));
                }
            }
        }
        fs::create_dir_all(index_dir).map_err(|e| format!("{}: {e}", index_dir.display()))?;
        let fst_path = index_dir.join("prefix.fst");
        let (prefixes_kept, next_entries, fst_bytes) = train.write_fst(&fst_path)?;
        stats.prefixes_kept = prefixes_kept;
        stats.next_entries = next_entries;
        stats.fst_bytes = fst_bytes;
        stats.build_secs = started.elapsed().as_secs_f64();

        let meta_path = index_dir.join("meta.json");
        let mut meta = serde_json::to_value(&stats).map_err(|e| e.to_string())?;
        if let Some(obj) = meta.as_object_mut() {
            obj.insert(
                "notice".into(),
                "RESEARCH ONLY - index contains third-party dialogue text - do not commit".into(),
            );
            obj.insert("structure".into(), "fst crate by Andrew Gallant (BurntSushi), MIT/Unlicense".into());
            obj.insert("rustc".into(), "1.85.0".into());
            obj.insert("datasets".into(), serde_json::json!([
                "daily-dialog",
                "empathetic-dialogues",
                "blended-skill-talk",
                "personachat-convai2",
                "personachat",
                "opensubtitles-en"
            ]));
        }
        fs::write(&meta_path, serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?)
            .map_err(|e| format!("{}: {e}", meta_path.display()))?;

        let hold_path = index_dir.join("holdout.jsonl");
        let mut w = BufWriter::new(
            File::create(&hold_path).map_err(|e| format!("{}: {e}", hold_path.display()))?,
        );
        for d in &holdout {
            serde_json::to_writer(&mut w, d).map_err(|e| e.to_string())?;
            w.write_all(b"\n").map_err(|e| e.to_string())?;
        }
        w.flush().map_err(|e| e.to_string())?;
        Ok((stats, holdout))
    }

    pub(crate) fn write_fst(&self, path: &Path) -> Result<(u64, u64, u64), String> {
        let mut keys: Vec<(Vec<u8>, u64)> = Vec::new();
        let mut prefixes_kept = 0u64;
        let mut next_entries = 0u64;
        for (prefix, slot) in &self.acc {
            let total: u64 = slot.end + slot.next.values().sum::<u64>();
            if total < MIN_COUNT {
                continue;
            }
            prefixes_kept += 1;
            let mut base = prefix.as_bytes().to_vec();
            base.push(SEP);
            // Empty next word stores packed (total << 32) | end_count.
            keys.push((base.clone(), (total << 32) | slot.end));
            let mut nexts: Vec<(&String, u64)> = slot
                .next
                .iter()
                .filter_map(|(w, c)| (*c >= MIN_COUNT).then_some((w, *c)))
                .collect();
            nexts.sort_by(|a, b| a.0.cmp(b.0));
            for (word, count) in nexts {
                let mut key = base.clone();
                key.extend_from_slice(word.as_bytes());
                keys.push((key, count));
                next_entries += 1;
            }
        }
        keys.sort_by(|a, b| a.0.cmp(&b.0));
        keys.dedup_by(|a, b| a.0 == b.0);
        let file = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut w = BufWriter::new(file);
        {
            let mut builder = MapBuilder::new(&mut w).map_err(|e| e.to_string())?;
            for (key, value) in &keys {
                builder.insert(key, *value).map_err(|e| e.to_string())?;
            }
            builder.finish().map_err(|e| e.to_string())?;
        }
        w.flush().map_err(|e| e.to_string())?;
        let fst_bytes = std::fs::metadata(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .len();
        Ok((prefixes_kept, next_entries, fst_bytes))
    }
}

impl Default for PrefixBuilder {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::PrefixIndex;
    use std::env;

    #[test]
    fn tiny_index_predicts_next_word_and_end() {
        let mut b = PrefixBuilder::new();
        for _ in 0..3 {
            b.add_turn(&["where".into(), "is".into(), "the".into(), "kettle".into()]);
        }
        b.add_turn(&["where".into(), "is".into(), "sam".into()]);
        // "where is" next: the x3, sam x1 (pruned). end 0.
        let dir = env::temp_dir().join(format!("horbm-prefix-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("prefix.fst");
        b.write_fst(&path).unwrap();
        let idx = PrefixIndex::load(&dir).unwrap();
        let hit = idx.lookup("where is", 5);
        assert!(hit.total >= 3);
        assert_eq!(hit.next[0].word, "the");
        assert_eq!(hit.next[0].count, 3);
        assert!(hit.p_end < 0.5);
        let end = idx.lookup("where is the kettle", 5);
        assert!(end.p_end > 0.9, "p_end={}", end.p_end);
        assert!(end.next.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
