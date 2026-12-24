//! Partner replies for short English utterances.
//!
//! `build-replies` reads the same dialogues as the prefix index, via
//! [`crate::extract::extract_english`], and keeps pairs `(turn i, turn i+1)`.
//! The map is an FST ([`fst`] by Andrew Gallant, MIT/Unlicense):
//! `normalize(utterance) -> group id`. The group lives in `replies.pack`
//! and holds the top few partner lines by frequency. The spoken line is
//! the most common one.
//!
//! The files are research-only dialogue text. They are written under the
//! index directory and must not be committed.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Write};
use std::path::Path;
use std::time::Instant;

use fst::{IntoStreamer, MapBuilder, Streamer};
use serde::Serialize;

use crate::extract::Dialogue;
use crate::normalize::{normalize, words};

/// A reply is kept only when it was said at least this often for that line.
pub const MIN_REPLY_COUNT: u32 = 2;
/// A short line with at least this many copies of its top reply may speak
/// before the knowledge cards.
pub const STRONG_COUNT: u32 = 4;
/// Partner lines stored per utterance, most frequent first.
pub const TOP_REPLIES: usize = 3;
/// Strong pack matches are short conversational lines.
pub const STRONG_MAX_WORDS: usize = 8;
/// A weaker match may still answer after the cards miss, up to this length.
pub const WEAK_MAX_WORDS: usize = 12;
pub const MAX_REPLY_WORDS: usize = 25;
pub const MAX_UTTERANCE_WORDS: usize = 12;

const PACK_MAGIC: &[u8; 4] = b"HREP";
const PACK_VERSION: u32 = 1;

const PROFANITY: &[&str] = &[
    "fuck", "fucking", "fucked", "fucker", "shit", "shitty", "bullshit", "bitch", "asshole",
    "bastard", "cunt", "dick", "piss", "slut", "whore", "nigger", "nigga", "faggot", "retard",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplyHit {
    pub text: String,
    pub count: u32,
    /// True when the normalised line is a stored key.
    pub exact: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReplyStats {
    pub pairs: u64,
    pub utterances: u64,
    pub replies: u64,
    pub skipped_filter: u64,
    pub skipped_rare: u64,
    pub min_count: u32,
    pub top_replies: usize,
    pub build_secs: f64,
    pub fst_bytes: u64,
    pub pack_bytes: u64,
}

struct Acc {
    count: u32,
    display: String,
}

/// Counts partner replies and writes `replies.fst` plus `replies.pack`.
pub struct ReplyBuilder {
    acc: HashMap<String, HashMap<String, Acc>>,
    pairs: u64,
    skipped_filter: u64,
}

impl ReplyBuilder {
    pub fn new() -> Self {
        Self {
            acc: HashMap::new(),
            pairs: 0,
            skipped_filter: 0,
        }
    }

    /// One user line and the next speaker's line.
    pub fn add_pair(&mut self, utterance: &str, reply: &str) {
        let Some(key) = screen(utterance, 1, MAX_UTTERANCE_WORDS) else {
            self.skipped_filter += 1;
            return;
        };
        let Some(display) = screen(reply, 1, MAX_REPLY_WORDS) else {
            self.skipped_filter += 1;
            return;
        };
        let norm_key = normalize(&key);
        let norm_reply = normalize(&display);
        if norm_key.is_empty() || norm_reply.is_empty() || norm_key == norm_reply {
            self.skipped_filter += 1;
            return;
        }
        self.pairs += 1;
        let slot = self.acc.entry(norm_key).or_default();
        let row = slot.entry(norm_reply).or_insert_with(|| Acc {
            count: 0,
            display: display.clone(),
        });
        row.count = row.count.saturating_add(1);
    }

    /// Walk every dialogue. Adjacent turns are the pairs. Hold-out is not
    /// applied: the owner asked for every turn pair.
    pub fn build_from_dialogues(
        dialogues: &[Dialogue],
        index_dir: &Path,
    ) -> Result<ReplyStats, String> {
        let started = Instant::now();
        let mut builder = Self::new();
        for dialogue in dialogues {
            let turns = &dialogue.turns;
            for i in 0..turns.len().saturating_sub(1) {
                builder.add_pair(&turns[i], &turns[i + 1]);
            }
        }
        builder.write(index_dir, started)
    }

    fn write(&self, index_dir: &Path, started: Instant) -> Result<ReplyStats, String> {
        fs::create_dir_all(index_dir).map_err(|e| format!("{}: {e}", index_dir.display()))?;
        let mut keys: Vec<(String, Vec<(u32, String)>)> = Vec::new();
        let mut skipped_rare = 0u64;
        for (utt, replies) in &self.acc {
            let mut rows: Vec<(u32, String)> = replies
                .values()
                .map(|row| (row.count, row.display.clone()))
                .collect();
            rows.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
            if rows.first().map(|(c, _)| *c).unwrap_or(0) < MIN_REPLY_COUNT {
                skipped_rare += 1;
                continue;
            }
            rows.truncate(TOP_REPLIES);
            keys.push((utt.clone(), rows));
        }
        keys.sort_by(|a, b| a.0.cmp(&b.0));

        let fst_path = index_dir.join("replies.fst");
        let pack_path = index_dir.join("replies.pack");
        let fst_bytes = write_fst(&fst_path, &keys)?;
        let pack_bytes = write_pack(&pack_path, &keys)?;
        let replies = keys.iter().map(|(_, rows)| rows.len() as u64).sum();
        let stats = ReplyStats {
            pairs: self.pairs,
            utterances: keys.len() as u64,
            replies,
            skipped_filter: self.skipped_filter,
            skipped_rare,
            min_count: MIN_REPLY_COUNT,
            top_replies: TOP_REPLIES,
            build_secs: started.elapsed().as_secs_f64(),
            fst_bytes,
            pack_bytes,
        };
        let meta_path = index_dir.join("replies.meta.json");
        let mut meta = serde_json::to_value(&stats).map_err(|e| e.to_string())?;
        if let Some(obj) = meta.as_object_mut() {
            obj.insert(
                "notice".into(),
                "RESEARCH ONLY - replies contain third-party dialogue text - do not commit".into(),
            );
            obj.insert(
                "structure".into(),
                "fst crate by Andrew Gallant (BurntSushi), MIT/Unlicense".into(),
            );
            obj.insert(
                "map".into(),
                "normalize(utterance) -> group id; replies.pack holds the top replies".into(),
            );
        }
        fs::write(
            &meta_path,
            serde_json::to_vec_pretty(&meta).map_err(|e| e.to_string())?,
        )
        .map_err(|e| format!("{}: {e}", meta_path.display()))?;
        Ok(stats)
    }
}

impl Default for ReplyBuilder {
    fn default() -> Self {
        Self::new()
    }
}

fn write_fst(path: &Path, keys: &[(String, Vec<(u32, String)>)]) -> Result<u64, String> {
    let file = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut w = BufWriter::new(file);
    {
        let mut builder = MapBuilder::new(&mut w).map_err(|e| e.to_string())?;
        for (i, (key, _)) in keys.iter().enumerate() {
            let id = u64::try_from(i).map_err(|_| "reply id overflow".to_string())?;
            builder
                .insert(key.as_bytes(), id)
                .map_err(|e| e.to_string())?;
        }
        builder.finish().map_err(|e| e.to_string())?;
    }
    w.flush().map_err(|e| e.to_string())?;
    let bytes = fs::metadata(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .len();
    Ok(bytes)
}

fn write_pack(path: &Path, keys: &[(String, Vec<(u32, String)>)]) -> Result<u64, String> {
    let file = File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut w = BufWriter::new(file);
    w.write_all(PACK_MAGIC).map_err(|e| e.to_string())?;
    write_u32(&mut w, PACK_VERSION)?;
    write_u32(&mut w, u32::try_from(keys.len()).unwrap_or(u32::MAX))?;
    for (_, rows) in keys {
        let n =
            u16::try_from(rows.len()).map_err(|_| "too many replies in one group".to_string())?;
        w.write_all(&n.to_le_bytes()).map_err(|e| e.to_string())?;
        for (count, text) in rows.iter().take(usize::from(n)) {
            write_u32(&mut w, *count)?;
            let bytes = text.as_bytes();
            let len =
                u16::try_from(bytes.len()).map_err(|_| "reply text is too long".to_string())?;
            w.write_all(&len.to_le_bytes()).map_err(|e| e.to_string())?;
            let take = usize::from(len).min(bytes.len());
            w.write_all(&bytes[..take]).map_err(|e| e.to_string())?;
        }
    }
    w.flush().map_err(|e| e.to_string())?;
    let bytes = fs::metadata(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .len();
    Ok(bytes)
}

fn write_u32(w: &mut impl Write, n: u32) -> Result<(), String> {
    w.write_all(&n.to_le_bytes()).map_err(|e| e.to_string())
}

/// Lowercase, drop a line that is the wrong length, or that carries a URL,
/// a persona marker, or a profane word.
fn screen(raw: &str, min_words: usize, max_words: usize) -> Option<String> {
    let display = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if display.is_empty() {
        return None;
    }
    let low = display.to_ascii_lowercase();
    if low.contains("http://")
        || low.contains("https://")
        || low.contains("www.")
        || low.contains("your persona")
        || low.contains("partner's persona")
        || low.contains("persona:")
        || low.contains("__silence__")
        || low.contains("_comma_")
    {
        return None;
    }
    let norm = normalize(&display);
    if norm.is_empty() {
        return None;
    }
    if words(&norm)
        .iter()
        .any(|w| *w == "persona" || PROFANITY.contains(w))
    {
        return None;
    }
    let n = words(&norm).len();
    if n < min_words || n > max_words {
        return None;
    }
    Some(display)
}

struct StoredReply {
    count: u32,
    text: String,
}

/// Loaded reply table. Absent when `GALION_CONVO_REPLIES` is unset.
pub struct PrefixReplies {
    map: fst::Map<Vec<u8>>,
    groups: Vec<Vec<StoredReply>>,
}

impl PrefixReplies {
    /// `path` may be the index directory, `replies.fst`, or `replies.pack`.
    pub fn load(path: &Path) -> Result<Self, String> {
        let dir = reply_dir(path);
        let fst_path = dir.join("replies.fst");
        let pack_path = dir.join("replies.pack");
        let bytes = fs::read(&fst_path).map_err(|e| format!("{}: {e}", fst_path.display()))?;
        let map = fst::Map::new(bytes).map_err(|e| format!("{}: {e}", fst_path.display()))?;
        let groups = read_pack(&pack_path)?;
        if map.len() != groups.len() {
            return Err(format!(
                "{}: fst has {} keys, pack has {} groups",
                dir.display(),
                map.len(),
                groups.len()
            ));
        }
        Ok(Self { map, groups })
    }

    /// Utterances that have a reply.
    pub fn len(&self) -> usize {
        self.groups.len()
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Exact key, or a last-word typo, with enough copies, on a short line.
    /// This may speak before the knowledge cards.
    pub fn strong(&self, raw: &str) -> Option<ReplyHit> {
        let norm = normalize(raw);
        let n = word_count(&norm);
        if n == 0 || n > STRONG_MAX_WORDS {
            return None;
        }
        if let Some(hit) = self.exact(&norm) {
            if hit.count >= STRONG_COUNT {
                return Some(hit);
            }
        }
        if (2..=6).contains(&n) {
            if let Some(hit) = self.substitute_last(&norm) {
                if hit.count >= STRONG_COUNT {
                    return Some(hit);
                }
            }
        }
        None
    }

    /// Any kept reply for this line, including a one-word slip, after cards miss.
    pub fn weak(&self, raw: &str) -> Option<ReplyHit> {
        let norm = normalize(raw);
        let n = word_count(&norm);
        if n == 0 || n > WEAK_MAX_WORDS {
            return None;
        }
        if let Some(hit) = self.exact(&norm) {
            return Some(hit);
        }
        if let Some(hit) = self.substitute_last(&norm) {
            return Some(hit);
        }
        self.one_word_off(&norm)
    }

    /// Chat lookup: exact key, then a stripped prefix, then token overlap.
    /// Every stored partner line for the winning key is returned, most
    /// frequent first, so a session can skip a reply it just used.
    /// The scan is capped. This does not walk the whole map.
    pub fn chat_candidates(&self, raw: &str) -> Vec<ReplyHit> {
        let norm = normalize(raw);
        if norm.is_empty() {
            return Vec::new();
        }
        if let Some(id) = self.map.get(norm.as_bytes()) {
            return self.hits_at(id, true);
        }
        let stripped = strip_chat_fillers(&norm);
        if stripped != norm && !stripped.is_empty() {
            if let Some(id) = self.map.get(stripped.as_bytes()) {
                return self.hits_at(id, false);
            }
        }
        if let Some(hit) = self.weak(raw) {
            if let Some(id) = self.id_for_reply(&norm, &stripped) {
                let mut rows = self.hits_at(id, hit.exact);
                if rows.is_empty() {
                    rows.push(hit);
                }
                return rows;
            }
            return vec![hit];
        }
        self.overlap_candidates(&norm)
    }

    fn id_for_reply(&self, norm: &str, stripped: &str) -> Option<u64> {
        if let Some(id) = self.map.get(norm.as_bytes()) {
            return Some(id);
        }
        if stripped != norm {
            if let Some(id) = self.map.get(stripped.as_bytes()) {
                return Some(id);
            }
        }
        None
    }

    fn overlap_candidates(&self, norm: &str) -> Vec<ReplyHit> {
        let query = words(norm);
        if query.is_empty() {
            return Vec::new();
        }
        let mut prefixes = Vec::new();
        prefixes.push(query[0].to_string());
        if query.len() >= 2 {
            prefixes.push(format!("{} {}", query[0], query[1]));
        }
        let mut best_id: Option<u64> = None;
        let mut best_score = 0usize;
        let mut seen = 0usize;
        for prefix in prefixes {
            for (key, id) in self.keys_with_prefix(&prefix, 64) {
                seen += 1;
                if seen > 96 {
                    break;
                }
                let score = token_overlap(&query, &words(&key));
                if score > best_score {
                    best_score = score;
                    best_id = Some(id);
                }
            }
        }
        let need = if query.len() <= 2 { 1 } else { 2 };
        if best_score < need {
            return Vec::new();
        }
        match best_id {
            Some(id) => self.hits_at(id, false),
            None => Vec::new(),
        }
    }

    fn keys_with_prefix(&self, prefix: &str, cap: usize) -> Vec<(String, u64)> {
        if prefix.is_empty() {
            return Vec::new();
        }
        let start = prefix.as_bytes().to_vec();
        let end = prefix_upper(&start);
        let mut stream = self.map.range().ge(start).lt(end).into_stream();
        let mut out = Vec::new();
        while let Some((key, id)) = stream.next() {
            if out.len() >= cap {
                break;
            }
            let Ok(text) = std::str::from_utf8(key) else {
                continue;
            };
            if text == prefix || text.starts_with(&format!("{prefix} ")) {
                out.push((text.to_string(), id));
            }
        }
        out
    }

    fn hits_at(&self, id: u64, exact: bool) -> Vec<ReplyHit> {
        let Some(group) = self.groups.get(usize::try_from(id).unwrap_or(usize::MAX)) else {
            return Vec::new();
        };
        group
            .iter()
            .map(|row| ReplyHit {
                text: row.text.clone(),
                count: row.count,
                exact,
            })
            .collect()
    }

    fn exact(&self, norm: &str) -> Option<ReplyHit> {
        let id = self.map.get(norm.as_bytes())?;
        self.hit_at(id, true)
    }

    fn substitute_last(&self, norm: &str) -> Option<ReplyHit> {
        let parts: Vec<&str> = words(norm);
        if parts.len() < 2 {
            return None;
        }
        let last = parts[parts.len() - 1];
        let prefix = parts[..parts.len() - 1].join(" ");
        let mut best: Option<ReplyHit> = None;
        for (word, id) in self.extensions(&prefix) {
            if edit_one(last, &word) {
                if let Some(hit) = self.hit_at(id, false) {
                    keep_better(&mut best, hit);
                }
            }
        }
        best
    }

    fn one_word_off(&self, norm: &str) -> Option<ReplyHit> {
        let parts: Vec<&str> = words(norm);
        if parts.len() < 2 {
            return None;
        }
        let mut best: Option<ReplyHit> = None;
        for skip in 0..parts.len() {
            let mut key = String::new();
            for (i, word) in parts.iter().enumerate() {
                if i == skip {
                    continue;
                }
                if !key.is_empty() {
                    key.push(' ');
                }
                key.push_str(word);
            }
            if let Some(hit) = self.exact(&key) {
                let mut hit = hit;
                hit.exact = false;
                keep_better(&mut best, hit);
            }
        }
        for (_word, id) in self.extensions(norm) {
            if let Some(hit) = self.hit_at(id, false) {
                keep_better(&mut best, hit);
            }
        }
        best
    }

    /// Keys that are `prefix` plus exactly one word. Capped so a common
    /// first word cannot scan the whole map.
    fn extensions(&self, prefix: &str) -> Vec<(String, u64)> {
        if prefix.is_empty() {
            return Vec::new();
        }
        let mut start = prefix.as_bytes().to_vec();
        start.push(b' ');
        let end = prefix_upper(&start);
        let mut stream = self.map.range().ge(start).lt(end).into_stream();
        let mut out = Vec::new();
        let mut seen = 0usize;
        while let Some((key, id)) = stream.next() {
            seen += 1;
            if seen > 48 {
                break;
            }
            let Ok(text) = std::str::from_utf8(key) else {
                continue;
            };
            let Some(rest) = text.strip_prefix(prefix).and_then(|s| s.strip_prefix(' ')) else {
                continue;
            };
            if rest.is_empty() || rest.contains(' ') {
                continue;
            }
            out.push((rest.to_string(), id));
        }
        out
    }

    fn hit_at(&self, id: u64, exact: bool) -> Option<ReplyHit> {
        let group = self.groups.get(usize::try_from(id).ok()?)?;
        let top = group.first()?;
        Some(ReplyHit {
            text: top.text.clone(),
            count: top.count,
            exact,
        })
    }
}

fn keep_better(slot: &mut Option<ReplyHit>, hit: ReplyHit) {
    let replace = match slot {
        None => true,
        Some(have) => hit.count > have.count || (hit.count == have.count && hit.text < have.text),
    };
    if replace {
        *slot = Some(hit);
    }
}

fn word_count(norm: &str) -> usize {
    if norm.is_empty() {
        0
    } else {
        words(norm).len()
    }
}

fn strip_chat_fillers(norm: &str) -> String {
    let mut parts: Vec<&str> = words(norm);
    const LEAD: &[&str] = &[
        "please", "so", "well", "um", "uh", "ok", "okay", "hey", "hi", "just",
    ];
    const TAIL: &[&str] = &["please", "thanks"];
    while parts.len() > 1 && LEAD.contains(&parts[0]) {
        parts.remove(0);
    }
    while parts.len() > 1 && TAIL.contains(&parts[parts.len() - 1]) {
        parts.pop();
    }
    parts.join(" ")
}

fn token_overlap(query: &[&str], key: &[&str]) -> usize {
    query.iter().filter(|word| key.contains(word)).count()
}

fn prefix_upper(prefix: &[u8]) -> Vec<u8> {
    let mut end = prefix.to_vec();
    while let Some(byte) = end.pop() {
        if byte < 0xff {
            end.push(byte + 1);
            return end;
        }
    }
    end.push(0xff);
    end
}

/// One character insert, delete, or swap. Both sides are at least two
/// bytes and the longer side is at least three, so "a" does not match "i".
fn edit_one(a: &str, b: &str) -> bool {
    if a == b {
        return false;
    }
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let (n, m) = (ab.len(), bb.len());
    if n.abs_diff(m) > 1 || n.max(m) < 3 || n.min(m) < 2 {
        return false;
    }
    if n == m {
        return ab.iter().zip(bb).filter(|(x, y)| x != y).count() == 1;
    }
    let (short, long) = if n < m { (ab, bb) } else { (bb, ab) };
    let mut i = 0usize;
    let mut j = 0usize;
    let mut skipped = false;
    while i < short.len() && j < long.len() {
        if short[i] == long[j] {
            i += 1;
            j += 1;
        } else if skipped {
            return false;
        } else {
            skipped = true;
            j += 1;
        }
    }
    true
}

pub fn reply_dir(path: &Path) -> std::path::PathBuf {
    if path.is_dir() {
        return path.to_path_buf();
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if name == "replies.fst" || name == "replies.pack" || name == "replies.meta.json" {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                return parent.to_path_buf();
            }
        }
    }
    path.to_path_buf()
}

fn read_pack(path: &Path) -> Result<Vec<Vec<StoredReply>>, String> {
    let mut file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() < 12 || &bytes[..4] != PACK_MAGIC {
        return Err(format!("{}: not a reply pack", path.display()));
    }
    let version = read_u32(&bytes, 4)?;
    if version != PACK_VERSION {
        return Err(format!("{}: reply pack version {version}", path.display()));
    }
    let groups_n = read_u32(&bytes, 8)? as usize;
    let mut at = 12usize;
    let mut groups = Vec::with_capacity(groups_n);
    for _ in 0..groups_n {
        if at + 2 > bytes.len() {
            return Err(format!("{}: truncated pack", path.display()));
        }
        let n = u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
        at += 2;
        let mut rows = Vec::with_capacity(n);
        for _ in 0..n {
            let count = read_u32(&bytes, at)?;
            at += 4;
            if at + 2 > bytes.len() {
                return Err(format!("{}: truncated reply", path.display()));
            }
            let len = u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
            at += 2;
            if at + len > bytes.len() {
                return Err(format!("{}: truncated reply text", path.display()));
            }
            let text = std::str::from_utf8(&bytes[at..at + len])
                .map_err(|_| format!("{}: reply text is not utf-8", path.display()))?
                .to_string();
            at += len;
            rows.push(StoredReply { count, text });
        }
        groups.push(rows);
    }
    Ok(groups)
}

fn read_u32(bytes: &[u8], at: usize) -> Result<u32, String> {
    if at + 4 > bytes.len() {
        return Err("truncated reply pack".into());
    }
    Ok(u32::from_le_bytes([
        bytes[at],
        bytes[at + 1],
        bytes[at + 2],
        bytes[at + 3],
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dialogues() -> Vec<Dialogue> {
        let mut turns_hello = Vec::new();
        for _ in 0..5 {
            turns_hello.push("How are you?".into());
            turns_hello.push("I am fine, thanks.".into());
        }
        turns_hello.push("How are you?".into());
        turns_hello.push("Pretty good.".into());
        vec![
            Dialogue {
                dataset: "fixture".into(),
                id: "1".into(),
                turns: turns_hello,
            },
            Dialogue {
                dataset: "fixture".into(),
                id: "2".into(),
                turns: vec![
                    "Thanks.".into(),
                    "You are welcome.".into(),
                    "Thanks.".into(),
                    "You are welcome.".into(),
                ],
            },
            Dialogue {
                dataset: "fixture".into(),
                id: "3".into(),
                turns: vec!["Hello.".into(), "This reply is fuck no.".into()],
            },
            Dialogue {
                dataset: "fixture".into(),
                id: "4".into(),
                turns: vec!["Look.".into(), "See https://example.com/now please.".into()],
            },
            Dialogue {
                dataset: "fixture".into(),
                id: "5".into(),
                turns: vec!["Hi.".into(), "your persona: i like tea".into()],
            },
            Dialogue {
                dataset: "fixture".into(),
                id: "6".into(),
                turns: vec!["Once.".into(), "Only once.".into()],
            },
        ]
    }

    #[test]
    fn common_reply_is_stored_and_a_rare_or_dirty_line_is_not() {
        let dir = std::env::temp_dir().join(format!("horbm-replies-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let stats = ReplyBuilder::build_from_dialogues(&dialogues(), &dir).unwrap();
        assert!(stats.utterances >= 2, "{stats:?}");
        let table = PrefixReplies::load(&dir).unwrap();
        let hit = table.strong("How are you?").unwrap();
        assert_eq!(hit.text, "I am fine, thanks.");
        assert!(hit.exact);
        assert!(hit.count >= STRONG_COUNT);
        let typo = table.strong("how are yu").unwrap();
        assert_eq!(typo.text, "I am fine, thanks.");
        assert!(!typo.exact);
        assert!(table.strong("thanks").is_none());
        let weak = table.weak("Thanks!").unwrap();
        assert_eq!(weak.text, "You are welcome.");
        assert!(table.strong("hello").is_none());
        assert!(table.weak("hello").is_none());
        assert!(table.weak("look").is_none());
        assert!(table.weak("hi").is_none());
        assert!(table.weak("once").is_none());
        let chat = table.chat_candidates("How are you?");
        assert_eq!(chat[0].text, "I am fine, thanks.");
        assert!(chat.len() >= 2, "{chat:?}");
        let stripped = table.chat_candidates("please how are you");
        assert_eq!(stripped[0].text, "I am fine, thanks.");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_long_ramble_is_not_a_key() {
        let mut b = ReplyBuilder::new();
        let long = "one two three four five six seven eight nine ten eleven twelve thirteen";
        b.add_pair(long, "ok");
        assert!(b.acc.is_empty());
    }
}
