//! Multi-stage Cleverbot / XiaoIce style retrieval over the local reply pack.

use std::collections::HashSet;
use std::path::Path;
use std::time::Instant;

use crate::normalize::{
    lookup_keys, pack_normalize, strip_leading_filler, strip_trailing_filler, words,
};
use crate::pack::{ReplyPack, StoredReply, DEFAULT_INDEX_DIR};
use crate::quality::{accept_reply, is_recent, sentence_penalty, topic_boost};

/// How many recent bot lines are treated as repeats.
pub const RECENT_WINDOW: usize = 6;
const OVERLAP_CANDIDATE_CAP: usize = 512;
const POSTING_TAKE: usize = 256;
const MIN_OVERLAP_JACCARD: f32 = 0.34;

/// Which lookup stage produced the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Exact,
    Prefix,
    Overlap,
}

/// One ranked conversational reply.
#[derive(Clone, Debug, PartialEq)]
pub struct ConvoCandidate {
    pub text: String,
    pub score: f32,
    pub stage: Stage,
    pub latency_us: u64,
}

/// Loaded pack and the retrieval pipeline.
pub struct ConvoEngine {
    pack: ReplyPack,
}

impl ConvoEngine {
    /// `path` may be the index directory, `replies.fst`, or `replies.pack`.
    pub fn load(path: &Path) -> Result<Self, String> {
        Ok(Self {
            pack: ReplyPack::load(path)?,
        })
    }

    /// `GALION_CONVO_REPLIES` when set, else [`DEFAULT_INDEX_DIR`].
    pub fn load_default() -> Result<Self, String> {
        if let Ok(path) = std::env::var("GALION_CONVO_REPLIES") {
            if !path.is_empty() {
                return Self::load(Path::new(&path));
            }
        }
        Self::load(Path::new(DEFAULT_INDEX_DIR))
    }

    pub fn len(&self) -> usize {
        self.pack.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pack.is_empty()
    }

    pub fn has_prefix_index(&self) -> bool {
        self.pack.has_prefix_index()
    }

    /// Best conversational reply for `input`, or `None` when the pack has
    /// no honest match.
    pub fn reply(
        &self,
        input: &str,
        recent_bot_replies: &[&str],
        active_topic_keywords: &[&str],
    ) -> Option<ConvoCandidate> {
        let started = Instant::now();
        let keys = lookup_keys(input);
        if keys.is_empty() {
            return None;
        }

        if let Some(hit) = self.stage_exact(&keys, recent_bot_replies, active_topic_keywords) {
            return Some(finish(hit, started));
        }
        if let Some(hit) = self.stage_prefix(&keys, recent_bot_replies, active_topic_keywords) {
            return Some(finish(hit, started));
        }
        if let Some(hit) = self.stage_overlap(&keys, recent_bot_replies, active_topic_keywords) {
            return Some(finish(hit, started));
        }
        None
    }

    fn stage_exact(
        &self,
        keys: &[String],
        recent: &[&str],
        topics: &[&str],
    ) -> Option<ConvoCandidate> {
        let mut best: Option<ConvoCandidate> = None;
        for key in keys {
            let Some(id) = self.pack.group_id(key) else {
                continue;
            };
            if let Some(hit) = self.pick(id, key, Stage::Exact, 1.0, recent, topics) {
                keep_better(&mut best, hit);
            }
        }
        best
    }

    fn stage_prefix(
        &self,
        keys: &[String],
        recent: &[&str],
        topics: &[&str],
    ) -> Option<ConvoCandidate> {
        let mut best: Option<ConvoCandidate> = None;
        for key in keys {
            for variant in prefix_variants(key) {
                if let Some(hit) = self.longest_stored_prefix(&variant, recent, topics) {
                    keep_better(&mut best, hit);
                }
            }
        }
        best
    }

    fn longest_stored_prefix(
        &self,
        key: &str,
        recent: &[&str],
        topics: &[&str],
    ) -> Option<ConvoCandidate> {
        let parts = words(key);
        if parts.is_empty() {
            return None;
        }
        let query_n = parts.len();
        // Drop trailing words. A one-word leftover only matches a one-word query.
        let min_keep = if query_n == 1 { 1 } else { 2 };
        for keep in (min_keep..=query_n).rev() {
            let candidate = parts[..keep].join(" ");
            for lookup in lookup_keys(&candidate) {
                let Some(id) = self.pack.group_id(&lookup) else {
                    continue;
                };
                let coverage = keep as f32 / query_n as f32;
                if let Some(hit) = self.pick(id, &lookup, Stage::Prefix, coverage, recent, topics) {
                    return Some(hit);
                }
            }
        }
        None
    }

    fn stage_overlap(
        &self,
        keys: &[String],
        recent: &[&str],
        topics: &[&str],
    ) -> Option<ConvoCandidate> {
        let query = keys
            .iter()
            .max_by_key(|k| words(k).len())
            .cloned()
            .unwrap_or_default();
        let q_words = words(&query);
        if q_words.len() < 2 {
            return None;
        }
        let q_tokens: Vec<&str> = q_words
            .iter()
            .copied()
            .filter(|w| !crate::normalize::is_stopword(w))
            .collect();
        let q_use: &[&str] = if q_tokens.is_empty() {
            &q_words
        } else {
            &q_tokens
        };

        let mut ids: Vec<u32> = Vec::new();
        let mut seen: HashSet<u32> = HashSet::new();
        if let Some(first) = q_words.first() {
            push_bucket(&mut ids, &mut seen, self.pack.first_word.get(*first));
        }
        let mut ranked_tokens: Vec<&str> = q_use.to_vec();
        ranked_tokens.sort_by_key(|t| self.pack.postings.get(*t).map(Vec::len).unwrap_or(0));
        for token in ranked_tokens.iter().take(4) {
            push_bucket(&mut ids, &mut seen, self.pack.postings.get(*token));
            if ids.len() >= OVERLAP_CANDIDATE_CAP {
                break;
            }
        }
        if ids.len() > OVERLAP_CANDIDATE_CAP {
            ids.truncate(OVERLAP_CANDIDATE_CAP);
        }

        let q_bigrams = bigrams(&q_words);
        let mut best: Option<ConvoCandidate> = None;
        for id in ids {
            let Some(stored) = self.pack.key_at(u64::from(id)) else {
                continue;
            };
            let s_words = words(stored);
            if s_words.is_empty() {
                continue;
            }
            let uni = jaccard(&q_words, &s_words);
            let bi = jaccard_owned(&q_bigrams, &bigrams(&s_words));
            if uni < MIN_OVERLAP_JACCARD && bi < 0.34 {
                continue;
            }
            let mix = 0.6 * uni + 0.4 * bi;
            if let Some(hit) = self.pick(u64::from(id), stored, Stage::Overlap, mix, recent, topics)
            {
                keep_better(&mut best, hit);
            }
        }
        best
    }

    fn pick(
        &self,
        id: u64,
        key: &str,
        stage: Stage,
        strength: f32,
        recent: &[&str],
        topics: &[&str],
    ) -> Option<ConvoCandidate> {
        let group = self.pack.group(id)?;
        let mut best: Option<(f32, &StoredReply)> = None;
        let top_count = group.first().map(|r| r.count).unwrap_or(1).max(1);
        for row in group {
            if !accept_reply(&row.text) {
                continue;
            }
            if is_recent(&row.text, recent, RECENT_WINDOW) {
                continue;
            }
            let freq = (row.count as f32 / top_count as f32).clamp(0.0, 1.0);
            let mut score = stage_score(stage, strength, freq);
            score -= sentence_penalty(&row.text);
            score += topic_boost(&row.text, key, topics);
            score = score.clamp(0.0, 1.0);
            let replace = match best {
                None => true,
                Some((have, prev)) => score > have || (score == have && row.text < prev.text),
            };
            if replace {
                best = Some((score, row));
            }
        }
        let (score, row) = best?;
        Some(ConvoCandidate {
            text: row.text.clone(),
            score,
            stage,
            latency_us: 0,
        })
    }
}

fn finish(mut hit: ConvoCandidate, started: Instant) -> ConvoCandidate {
    hit.latency_us = started.elapsed().as_micros() as u64;
    hit
}

fn stage_score(stage: Stage, strength: f32, freq: f32) -> f32 {
    match stage {
        Stage::Exact => 0.82 + 0.12 * freq + 0.06 * strength.clamp(0.0, 1.0),
        Stage::Prefix => 0.50 + 0.20 * strength.clamp(0.0, 1.0) + 0.08 * freq,
        Stage::Overlap => 0.18 + 0.34 * strength.clamp(0.0, 1.0) + 0.06 * freq,
    }
}

fn prefix_variants(key: &str) -> Vec<String> {
    let mut out = Vec::new();
    push_unique(&mut out, key.to_string());
    let lead = strip_leading_filler(key);
    push_unique(&mut out, lead.clone());
    let trail = strip_trailing_filler(key);
    push_unique(&mut out, trail.clone());
    let both = strip_trailing_filler(&lead);
    push_unique(&mut out, both);
    out
}

fn push_unique(out: &mut Vec<String>, key: String) {
    if !key.is_empty() && !out.iter().any(|have| have == &key) {
        out.push(key);
    }
}

fn push_bucket(ids: &mut Vec<u32>, seen: &mut HashSet<u32>, bucket: Option<&Vec<u32>>) {
    let Some(bucket) = bucket else {
        return;
    };
    for &id in bucket.iter().take(POSTING_TAKE) {
        if seen.insert(id) {
            ids.push(id);
            if ids.len() >= OVERLAP_CANDIDATE_CAP {
                return;
            }
        }
    }
}

fn bigrams(parts: &[&str]) -> Vec<String> {
    if parts.len() < 2 {
        return Vec::new();
    }
    parts
        .windows(2)
        .map(|w| format!("{} {}", w[0], w[1]))
        .collect()
}

fn jaccard(a: &[&str], b: &[&str]) -> f32 {
    let aset: HashSet<&str> = a.iter().copied().collect();
    let bset: HashSet<&str> = b.iter().copied().collect();
    let union = aset.union(&bset).count();
    if union == 0 {
        0.0
    } else {
        aset.intersection(&bset).count() as f32 / union as f32
    }
}

fn jaccard_owned(a: &[String], b: &[String]) -> f32 {
    let aa: Vec<&str> = a.iter().map(String::as_str).collect();
    let bb: Vec<&str> = b.iter().map(String::as_str).collect();
    jaccard(&aa, &bb)
}

fn keep_better(slot: &mut Option<ConvoCandidate>, hit: ConvoCandidate) {
    let replace = match slot {
        None => true,
        Some(have) => hit.score > have.score || (hit.score == have.score && hit.text < have.text),
    };
    if replace {
        *slot = Some(hit);
    }
}

/// Fold a line the same way the on-disk pack keys were written.
pub fn normalize_input(raw: &str) -> String {
    pack_normalize(raw)
}
