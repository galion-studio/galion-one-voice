//! Load an FST prefix map and answer next-word and end-of-turn queries.

use std::fs;
use std::path::Path;

use fst::{IntoStreamer, Streamer};

use crate::builder::SEP;
use crate::normalize::normalize;

/// One suggested next word and how often it followed the prefix in training.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Completion {
    pub word: String,
    pub count: u64,
}

/// Result of a prefix lookup.
#[derive(Clone, Debug, PartialEq)]
pub struct PrefixLookup {
    pub prefix: String,
    pub next: Vec<Completion>,
    pub end_count: u64,
    pub total: u64,
    pub p_end: f64,
}

impl PrefixLookup {
    fn unknown(prefix: String) -> Self {
        Self {
            prefix,
            next: Vec::new(),
            end_count: 0,
            total: 0,
            p_end: 0.0,
        }
    }
}

/// Memory-resident FST map.
pub struct PrefixIndex {
    map: fst::Map<Vec<u8>>,
}

impl PrefixIndex {
    /// Load `prefix.fst` from `index_dir`.
    pub fn load(index_dir: &Path) -> Result<Self, String> {
        let path = index_dir.join("prefix.fst");
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let map = fst::Map::new(bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self { map })
    }

    /// Top-`k` next words and P(end of turn | prefix). `raw_prefix` is normalised first.
    pub fn lookup(&self, raw_prefix: &str, k: usize) -> PrefixLookup {
        let prefix = normalize(raw_prefix);
        self.lookup_norm(&prefix, k)
    }

    fn lookup_norm(&self, prefix: &str, k: usize) -> PrefixLookup {
        let mut base = prefix.as_bytes().to_vec();
        base.push(SEP);
        let packed = self.map.get(&base);
        let Some(packed) = packed else {
            return PrefixLookup::unknown(prefix.to_string());
        };
        let total = packed >> 32;
        let end_count = packed & 0xFFFF_FFFF;
        if total == 0 {
            return PrefixLookup::unknown(prefix.to_string());
        }
        let p_end = end_count as f64 / total as f64;
        let upper = {
            let mut u = base.clone();
            u.push(0xFF);
            u
        };
        let mut stream = self
            .map
            .range()
            .gt(base.as_slice())
            .le(upper.as_slice())
            .into_stream();
        let mut next = Vec::new();
        while let Some((key, count)) = stream.next() {
            if !key.starts_with(&base) {
                break;
            }
            let word = match std::str::from_utf8(&key[base.len()..]) {
                Ok(w) if !w.is_empty() => w.to_string(),
                _ => continue,
            };
            next.push(Completion { word, count });
        }
        next.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.word.cmp(&b.word)));
        if k > 0 && next.len() > k {
            next.truncate(k);
        }
        PrefixLookup {
            prefix: prefix.to_string(),
            next,
            end_count,
            total,
            p_end,
        }
    }

    /// Greedy completion of `raw_prefix` until P(end) >= `end_threshold` or no next word.
    pub fn complete(&self, raw_prefix: &str, max_extra: usize, end_threshold: f64) -> String {
        let mut prefix = normalize(raw_prefix);
        if prefix.is_empty() {
            return prefix;
        }
        for _ in 0..max_extra {
            let hit = self.lookup_norm(&prefix, 1);
            if hit.total == 0 {
                break;
            }
            if hit.p_end >= end_threshold {
                break;
            }
            let Some(next) = hit.next.first() else {
                break;
            };
            if !prefix.is_empty() {
                prefix.push(' ');
            }
            prefix.push_str(&next.word);
        }
        prefix
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builder::PrefixBuilder;

    #[test]
    fn complete_stops_at_end_threshold() {
        let mut b = PrefixBuilder::new();
        for _ in 0..4 {
            b.add_turn(&["how".into(), "are".into(), "you".into()]);
        }
        let dir = std::env::temp_dir().join(format!("horbm-prefix-complete-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        b.write_fst(&dir.join("prefix.fst")).unwrap();
        let idx = PrefixIndex::load(&dir).unwrap();
        assert_eq!(idx.complete("How are", 8, 0.5), "how are you");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
