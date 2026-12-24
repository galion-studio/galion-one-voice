//! Load `replies.fst` + `replies.pack` (HREP v1) and optional `prefix.fst`.
//!
//! On-disk layout matches `voice-stack/horbm-prefix`:
//! `normalize(utterance) -> group id`, pack holds the top partner lines.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use fst::Streamer;

use crate::normalize::{is_stopword, pack_normalize, words};

const PACK_MAGIC: &[u8; 4] = b"HREP";
const PACK_VERSION: u32 = 1;
const PREFIX_SEP: u8 = 0x1F;

/// One stored partner line.
#[derive(Clone, Debug)]
pub struct StoredReply {
    pub count: u32,
    pub text: String,
}

/// Loaded reply table plus lookup buckets.
pub struct ReplyPack {
    pub map: fst::Map<Vec<u8>>,
    pub groups: Vec<Vec<StoredReply>>,
    pub keys: Vec<String>,
    /// First word of the stored key -> group ids.
    pub first_word: HashMap<String, Vec<u32>>,
    /// Content token -> group ids.
    pub postings: HashMap<String, Vec<u32>>,
    pub prefix: Option<PrefixMap>,
}

/// Optional next-word FST from `prefix.fst`.
pub struct PrefixMap {
    map: fst::Map<Vec<u8>>,
}

impl PrefixMap {
    pub fn load(index_dir: &Path) -> Result<Self, String> {
        let path = index_dir.join("prefix.fst");
        let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let map = fst::Map::new(bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Self { map })
    }

    /// Packed `(total, end_count)` for a normalised prefix, if present.
    pub fn end_stats(&self, raw_prefix: &str) -> Option<(u64, u64)> {
        let prefix = pack_normalize(raw_prefix);
        let mut base = prefix.as_bytes().to_vec();
        base.push(PREFIX_SEP);
        let packed = self.map.get(&base)?;
        let total = packed >> 32;
        let end_count = packed & 0xFFFF_FFFF;
        if total == 0 {
            None
        } else {
            Some((total, end_count))
        }
    }
}

impl ReplyPack {
    /// `path` may be the index directory, `replies.fst`, or `replies.pack`.
    /// `prefix.fst` is loaded when the file is present.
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
        let keys = collect_keys(&map, groups.len())?;
        let (first_word, postings) = build_buckets(&keys);
        let prefix = if dir.join("prefix.fst").is_file() {
            Some(PrefixMap::load(&dir)?)
        } else {
            None
        };
        Ok(Self {
            map,
            groups,
            keys,
            first_word,
            postings,
            prefix,
        })
    }

    pub fn len(&self) -> usize {
        self.groups.len()
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    pub fn has_prefix_index(&self) -> bool {
        self.prefix.is_some()
    }

    pub fn group_id(&self, key: &str) -> Option<u64> {
        self.map.get(key.as_bytes())
    }

    pub fn group(&self, id: u64) -> Option<&[StoredReply]> {
        self.groups
            .get(usize::try_from(id).ok()?)
            .map(Vec::as_slice)
    }

    pub fn key_at(&self, id: u64) -> Option<&str> {
        self.keys.get(usize::try_from(id).ok()?).map(String::as_str)
    }
}

pub fn reply_dir(path: &Path) -> PathBuf {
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

fn collect_keys(map: &fst::Map<Vec<u8>>, n: usize) -> Result<Vec<String>, String> {
    let mut keys = vec![String::new(); n];
    let mut stream = map.stream();
    let mut seen = 0usize;
    while let Some((key, id)) = stream.next() {
        let text =
            std::str::from_utf8(key).map_err(|_| "reply fst key is not utf-8".to_string())?;
        let slot = usize::try_from(id).map_err(|_| "reply id overflow".to_string())?;
        if slot >= n {
            return Err(format!("reply fst id {id} is outside the pack"));
        }
        keys[slot] = text.to_string();
        seen += 1;
    }
    if seen != n {
        return Err(format!("reply fst streamed {seen} keys, pack has {n}"));
    }
    if keys.iter().any(|k| k.is_empty()) {
        return Err("reply fst is missing a key for a pack group".into());
    }
    Ok(keys)
}

fn build_buckets(keys: &[String]) -> (HashMap<String, Vec<u32>>, HashMap<String, Vec<u32>>) {
    let mut first_word: HashMap<String, Vec<u32>> = HashMap::new();
    let mut postings: HashMap<String, Vec<u32>> = HashMap::new();
    for (i, key) in keys.iter().enumerate() {
        let Ok(id) = u32::try_from(i) else {
            break;
        };
        let parts = words(key);
        if let Some(first) = parts.first() {
            first_word.entry((*first).to_string()).or_default().push(id);
        }
        let mut seen: Vec<&str> = Vec::new();
        for word in parts {
            if is_stopword(word) {
                continue;
            }
            if seen.contains(&word) {
                continue;
            }
            seen.push(word);
            postings.entry(word.to_string()).or_default().push(id);
        }
    }
    (first_word, postings)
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

/// Default on-laptop index directory (WSL path to `G:\galion\work\horbm-prefix\index`).
pub const DEFAULT_INDEX_DIR: &str = "/mnt/g/galion/work/horbm-prefix/index";
