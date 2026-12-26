// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Local-only episodic user memory. One JSONL file. Consent starts denied.
//!
//! [`EpisodicStore::open`] does not create the file. [`EpisodicStore::remember`]
//! writes only when the store was opened with [`Consent::Grant`] and the call
//! passes [`Consent::Grant`]. [`EpisodicStore::open_from_flag`] grants only
//! when the trimmed flag is the word `grant`.
//!
//! [`EpisodicStore::retract`] appends a tombstone, drops the key from recall,
//! and compact-rewrites the file so the forgotten text is gone.
//! [`EpisodicStore::clear_all`] empties the store. Live records stay at or
//! under the cap. Compaction is one linear rewrite.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Live records kept after compaction. A write past this drops the oldest key.
pub const DEFAULT_CAP: usize = 256;
/// Hits returned by one [`EpisodicStore::recall`].
pub const HIT_CAP: usize = 8;
/// Longest key accepted by [`EpisodicStore::remember`].
pub const MAX_KEY_BYTES: usize = 256;
/// Longest value accepted by [`EpisodicStore::remember`].
pub const MAX_VALUE_BYTES: usize = 4096;
/// Longest JSONL line read or written. A longer line is skipped on load.
pub const MAX_LINE_BYTES: usize = 16 * 1024;
/// Longest JSONL file loaded. A larger file is refused.
pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
/// Schema version written on every line.
pub const SCHEMA_VERSION: u32 = 1;

const GRANT_WORD: &str = "grant";

/// Remember consent for one store or one write. Default is [`Consent::Deny`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Consent {
    Deny,
    Grant,
}

impl Consent {
    pub fn is_grant(self) -> bool {
        matches!(self, Consent::Grant)
    }
}

impl Default for Consent {
    fn default() -> Self {
        Consent::Deny
    }
}

/// Outcome of [`EpisodicStore::remember`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Remember {
    Stored,
    Denied,
    Empty,
    TooLong,
}

/// One live hit from [`EpisodicStore::recall`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub key: String,
    pub value: String,
    pub seq: u64,
}

/// Why a store operation failed.
#[derive(Debug)]
pub enum StoreError {
    Io(io::Error),
    FileTooLarge,
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Io(err) => write!(f, "{err}"),
            StoreError::FileTooLarge => write!(f, "episodic jsonl exceeds {MAX_FILE_BYTES} bytes"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<io::Error> for StoreError {
    fn from(err: io::Error) -> Self {
        StoreError::Io(err)
    }
}

/// Default JSONL path on Maciej's laptop disk `G:`.
///
/// Windows: `G:\galion\memory\episodic.jsonl`.
/// Other hosts (WSL): `/mnt/g/galion/memory/episodic.jsonl`.
pub fn default_store_path() -> PathBuf {
    #[cfg(windows)]
    {
        PathBuf::from(r"G:\galion\memory\episodic.jsonl")
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/mnt/g/galion/memory/episodic.jsonl")
    }
}

/// Consent-gated episodic store. Deny does not open or create the file.
pub struct EpisodicStore {
    consent: Consent,
    cap: usize,
    backend: Backend,
    live: HashMap<String, Live>,
    /// Oldest live key first. Cap eviction pops the front.
    order: Vec<String>,
    seq: u64,
    lines_since_compact: usize,
}

#[derive(Debug, Clone)]
struct Live {
    value: String,
    seq: u64,
}

enum Backend {
    File { path: PathBuf },
    Memory { lines: Vec<String> },
}

#[derive(Debug, Serialize, Deserialize)]
struct Line {
    v: u32,
    op: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    value: Option<String>,
    seq: u64,
}

impl EpisodicStore {
    /// Deny by default. The file is not created and is not read.
    pub fn open(path: impl AsRef<Path>) -> Self {
        Self::open_with(path, Consent::Deny, DEFAULT_CAP)
    }

    /// `grant` after trim is the only grant. Any other flag, including `None`,
    /// opens denied. This does not read the process environment.
    pub fn open_from_flag(path: impl AsRef<Path>, flag: Option<&str>) -> Self {
        if flag.map(str::trim) == Some(GRANT_WORD) {
            Self::open_granted(path)
        } else {
            Self::open(path)
        }
    }

    /// Open with remember granted. Loads an existing JSONL if it is present.
    /// Does not create the file.
    pub fn open_granted(path: impl AsRef<Path>) -> Self {
        Self::open_with(path, Consent::Grant, DEFAULT_CAP)
    }

    /// Open with an explicit consent bit and live-record cap.
    pub fn open_with(path: impl AsRef<Path>, consent: Consent, cap: usize) -> Self {
        let cap = cap.max(1);
        let mut store = Self {
            consent,
            cap,
            backend: Backend::File {
                path: path.as_ref().to_path_buf(),
            },
            live: HashMap::new(),
            order: Vec::new(),
            seq: 0,
            lines_since_compact: 0,
        };
        if consent.is_grant() {
            let _ = store.load();
        }
        store
    }

    /// In-memory JSONL buffer. Same consent and cap rules. No file is written.
    pub fn memory(consent: Consent) -> Self {
        Self::memory_with_cap(consent, DEFAULT_CAP)
    }

    pub fn memory_with_cap(consent: Consent, cap: usize) -> Self {
        Self {
            consent,
            cap: cap.max(1),
            backend: Backend::Memory { lines: Vec::new() },
            live: HashMap::new(),
            order: Vec::new(),
            seq: 0,
            lines_since_compact: 0,
        }
    }

    pub fn consent(&self) -> Consent {
        self.consent
    }

    pub fn cap(&self) -> usize {
        self.cap
    }

    pub fn live_count(&self) -> usize {
        self.live.len()
    }

    pub fn path(&self) -> Option<&Path> {
        match &self.backend {
            Backend::File { path } => Some(path.as_path()),
            Backend::Memory { .. } => None,
        }
    }

    /// Withdraw remember. RAM is wiped. The file stays. A later grant reloads it.
    pub fn set_consent(&mut self, consent: Consent) {
        if self.consent == consent {
            return;
        }
        self.consent = consent;
        self.wipe_ram();
        if consent.is_grant() {
            let _ = self.load();
        }
    }

    /// Write `key`/`value` when both the store and `consent` are grant.
    /// Deny writes nothing and does not create the file.
    pub fn remember(&mut self, key: &str, value: &str, consent: Consent) -> Remember {
        if !self.consent.is_grant() || !consent.is_grant() {
            return Remember::Denied;
        }
        let key = key.trim();
        let value = value.trim();
        if key.is_empty() || value.is_empty() {
            return Remember::Empty;
        }
        if key.len() > MAX_KEY_BYTES || value.len() > MAX_VALUE_BYTES {
            return Remember::TooLong;
        }
        self.seq = self.seq.saturating_add(1);
        let line = Line {
            v: SCHEMA_VERSION,
            op: "put".to_string(),
            key: Some(key.to_string()),
            value: Some(value.to_string()),
            seq: self.seq,
        };
        if self.append_line(&line).is_err() {
            return Remember::Denied;
        }
        self.put_live(key.to_string(), value.to_string(), self.seq);
        if self.live.len() > self.cap {
            self.evict_oldest();
            let _ = self.compact();
        } else if self.lines_since_compact > self.cap {
            let _ = self.compact();
        }
        Remember::Stored
    }

    /// Keyword or key match. Deny returns no hits and does not read the file.
    /// Exact key matches come first, then other hits, newest first, at most
    /// [`HIT_CAP`].
    pub fn recall(&self, query: &str) -> Vec<Hit> {
        if !self.consent.is_grant() {
            return Vec::new();
        }
        let query = query.trim();
        if query.is_empty() {
            return Vec::new();
        }
        let q = query.to_lowercase();
        let tokens: Vec<&str> = q.split_whitespace().collect();
        let mut exact = Vec::new();
        let mut rest = Vec::new();
        for key in self.order.iter().rev() {
            let Some(live) = self.live.get(key) else {
                continue;
            };
            let key_l = key.to_lowercase();
            let value_l = live.value.to_lowercase();
            let hit = Hit {
                key: key.clone(),
                value: live.value.clone(),
                seq: live.seq,
            };
            if key_l == q {
                exact.push(hit);
            } else if tokens
                .iter()
                .all(|tok| key_l.contains(tok) || value_l.contains(tok))
            {
                rest.push(hit);
            }
        }
        exact.extend(rest);
        exact.truncate(HIT_CAP);
        exact
    }

    /// Tombstone `key`, drop it from recall, then compact. Returns true when a
    /// live key was retracted. Deny writes nothing.
    pub fn retract(&mut self, key: &str) -> bool {
        if !self.consent.is_grant() {
            return false;
        }
        let key = key.trim();
        if key.is_empty() || !self.live.contains_key(key) {
            return false;
        }
        self.seq = self.seq.saturating_add(1);
        let line = Line {
            v: SCHEMA_VERSION,
            op: "tombstone".to_string(),
            key: Some(key.to_string()),
            value: None,
            seq: self.seq,
        };
        if self.append_line(&line).is_err() {
            return false;
        }
        self.drop_live(key);
        let _ = self.compact();
        true
    }

    /// Empty the store. Granted: rewrite an empty file (or memory buffer).
    /// Denied: wipe RAM only and leave any existing file unread.
    pub fn clear_all(&mut self) {
        self.wipe_ram();
        if !self.consent.is_grant() {
            return;
        }
        self.seq = self.seq.saturating_add(1);
        let _ = self.compact();
    }

    /// True when `snippet` is still in a live value or, for a file store, in
    /// the JSONL bytes. After [`Self::retract`] and compact this is false for
    /// the forgotten text.
    pub fn holds_text(&self, snippet: &str) -> bool {
        if !self.consent.is_grant() || snippet.is_empty() {
            return false;
        }
        if self.live.values().any(|live| live.value.contains(snippet)) {
            return true;
        }
        match &self.backend {
            Backend::Memory { lines } => lines.iter().any(|line| line.contains(snippet)),
            Backend::File { path } => fs::read_to_string(path)
                .map(|text| text.contains(snippet))
                .unwrap_or(false),
        }
    }

    /// Rewrite the JSONL (or memory buffer) with live `put` lines only.
    /// One pass over the live order. Tombstones and superseded puts drop out.
    pub fn compact(&mut self) -> Result<(), StoreError> {
        if !self.consent.is_grant() {
            return Ok(());
        }
        let mut lines = Vec::with_capacity(self.order.len());
        for key in &self.order {
            let Some(live) = self.live.get(key) else {
                continue;
            };
            let line = Line {
                v: SCHEMA_VERSION,
                op: "put".to_string(),
                key: Some(key.clone()),
                value: Some(live.value.clone()),
                seq: live.seq,
            };
            lines.push(encode_line(&line)?);
        }
        self.write_all_lines(&lines)?;
        self.lines_since_compact = 0;
        Ok(())
    }

    fn wipe_ram(&mut self) {
        self.live.clear();
        self.order.clear();
        self.seq = 0;
        self.lines_since_compact = 0;
    }

    fn put_live(&mut self, key: String, value: String, seq: u64) {
        if self.live.contains_key(&key) {
            self.order.retain(|existing| existing != &key);
        }
        self.live.insert(key.clone(), Live { value, seq });
        self.order.push(key);
    }

    fn drop_live(&mut self, key: &str) {
        self.live.remove(key);
        self.order.retain(|existing| existing != key);
    }

    fn evict_oldest(&mut self) {
        while self.live.len() > self.cap {
            let Some(oldest) = self.order.first().cloned() else {
                break;
            };
            self.drop_live(&oldest);
        }
    }

    fn load(&mut self) -> Result<(), StoreError> {
        self.wipe_ram();
        let lines = self.read_lines()?;
        for raw in lines {
            let Some(line) = decode_line(&raw) else {
                continue;
            };
            if line.v != SCHEMA_VERSION {
                continue;
            }
            self.seq = self.seq.max(line.seq);
            match line.op.as_str() {
                "put" => {
                    let (Some(key), Some(value)) = (line.key, line.value) else {
                        continue;
                    };
                    if key.is_empty() || value.is_empty() {
                        continue;
                    }
                    self.put_live(key, value, line.seq);
                }
                "tombstone" => {
                    if let Some(key) = line.key {
                        self.drop_live(&key);
                    }
                }
                "clear" => {
                    self.live.clear();
                    self.order.clear();
                }
                _ => {}
            }
        }
        if self.live.len() > self.cap {
            self.evict_oldest();
            self.compact()?;
        }
        Ok(())
    }

    fn read_lines(&self) -> Result<Vec<String>, StoreError> {
        match &self.backend {
            Backend::Memory { lines } => Ok(lines.clone()),
            Backend::File { path } => {
                if !path.is_file() {
                    return Ok(Vec::new());
                }
                let meta = fs::metadata(path)?;
                if meta.len() > MAX_FILE_BYTES {
                    return Err(StoreError::FileTooLarge);
                }
                let file = File::open(path)?;
                let reader = BufReader::new(file);
                let mut out = Vec::new();
                for line in reader.lines() {
                    let line = line?;
                    if line.len() > MAX_LINE_BYTES {
                        continue;
                    }
                    if !line.trim().is_empty() {
                        out.push(line);
                    }
                }
                Ok(out)
            }
        }
    }

    fn append_line(&mut self, line: &Line) -> Result<(), StoreError> {
        let encoded = encode_line(line)?;
        if encoded.len() > MAX_LINE_BYTES {
            return Err(StoreError::Io(io::Error::new(
                io::ErrorKind::InvalidInput,
                "jsonl line too long",
            )));
        }
        match &mut self.backend {
            Backend::Memory { lines } => {
                lines.push(encoded);
            }
            Backend::File { path } => {
                if let Some(parent) = path.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent)?;
                    }
                }
                let mut file = OpenOptions::new().create(true).append(true).open(path)?;
                writeln!(file, "{encoded}")?;
                file.flush()?;
            }
        }
        self.lines_since_compact = self.lines_since_compact.saturating_add(1);
        Ok(())
    }

    fn write_all_lines(&mut self, lines: &[String]) -> Result<(), StoreError> {
        match &mut self.backend {
            Backend::Memory { lines: buf } => {
                *buf = lines.to_vec();
                Ok(())
            }
            Backend::File { path } => {
                if lines.is_empty() {
                    if path.is_file() {
                        fs::write(path, b"")?;
                    }
                    return Ok(());
                }
                if let Some(parent) = path.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent)?;
                    }
                }
                let tmp = tmp_path(path);
                {
                    let mut file = File::create(&tmp)?;
                    for line in lines {
                        writeln!(file, "{line}")?;
                    }
                    file.flush()?;
                    file.sync_all()?;
                }
                replace_file(&tmp, path)?;
                Ok(())
            }
        }
    }
}

fn encode_line(line: &Line) -> Result<String, StoreError> {
    serde_json::to_string(line).map_err(|err| {
        StoreError::Io(io::Error::new(io::ErrorKind::InvalidData, err.to_string()))
    })
}

fn decode_line(raw: &str) -> Option<Line> {
    serde_json::from_str(raw).ok()
}

fn tmp_path(path: &Path) -> PathBuf {
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    PathBuf::from(tmp)
}

fn replace_file(tmp: &Path, dest: &Path) -> io::Result<()> {
    match fs::rename(tmp, dest) {
        Ok(()) => Ok(()),
        Err(_) => {
            if dest.exists() {
                fs::remove_file(dest)?;
            }
            fs::rename(tmp, dest)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT: AtomicU64 = AtomicU64::new(1);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new() -> Self {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let path = std::env::temp_dir().join(format!(
                "horbm-episodic-{}-{}-{}",
                std::process::id(),
                n,
                nanos
            ));
            fs::create_dir_all(&path).expect("temp dir");
            Self { path }
        }

        fn jsonl(&self) -> PathBuf {
            self.path.join("episodic.jsonl")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn deny_by_default_writes_nothing() {
        let dir = TempDir::new();
        let path = dir.jsonl();
        let mut store = EpisodicStore::open(&path);
        assert_eq!(store.consent(), Consent::Deny);
        assert_eq!(
            store.remember("kettle", "on the stove", Consent::Grant),
            Remember::Denied
        );
        assert_eq!(
            store.remember("kettle", "on the stove", Consent::Deny),
            Remember::Denied
        );
        assert!(store.recall("kettle").is_empty());
        assert!(!path.exists());
        assert_eq!(store.live_count(), 0);
    }

    #[test]
    fn only_the_grant_word_opens_the_file() {
        let dir = TempDir::new();
        let path = dir.jsonl();
        for flag in [
            None,
            Some(""),
            Some("yes"),
            Some("true"),
            Some("GRANT"),
            Some("granted"),
        ] {
            let store = EpisodicStore::open_from_flag(&path, flag);
            assert_eq!(store.consent(), Consent::Deny, "flag {flag:?}");
        }
        let granted = EpisodicStore::open_from_flag(&path, Some(" grant "));
        assert_eq!(granted.consent(), Consent::Grant);
        assert!(!path.exists());
    }

    #[test]
    fn remember_then_recall_from_file() {
        let dir = TempDir::new();
        let path = dir.jsonl();
        let mut store = EpisodicStore::open_granted(&path);
        assert_eq!(
            store.remember("kettle", "on the stove", Consent::Grant),
            Remember::Stored
        );
        assert_eq!(
            store.remember("sister", "lives in oslo", Consent::Grant),
            Remember::Stored
        );
        let hits = store.recall("kettle");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].key, "kettle");
        assert_eq!(hits[0].value, "on the stove");
        let keyword = store.recall("oslo");
        assert_eq!(keyword.len(), 1);
        assert_eq!(keyword[0].key, "sister");
        drop(store);

        let reopened = EpisodicStore::open_granted(&path);
        let hits = reopened.recall("kettle");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].value, "on the stove");
    }

    #[test]
    fn remember_requires_call_consent_even_when_store_is_granted() {
        let mut store = EpisodicStore::memory(Consent::Grant);
        assert_eq!(
            store.remember("kettle", "on the stove", Consent::Deny),
            Remember::Denied
        );
        assert!(store.recall("kettle").is_empty());
        assert_eq!(store.live_count(), 0);
    }

    #[test]
    fn retract_tombstone_then_compact_forgets_cleanly() {
        let dir = TempDir::new();
        let path = dir.jsonl();
        let mut store = EpisodicStore::open_granted(&path);
        assert_eq!(
            store.remember("kettle", "on the stove", Consent::Grant),
            Remember::Stored
        );
        assert!(store.holds_text("on the stove"));
        assert!(store.retract("kettle"));
        assert!(store.recall("kettle").is_empty());
        assert!(!store.holds_text("on the stove"));
        assert!(!store.retract("kettle"));
        let raw = fs::read_to_string(&path).unwrap_or_default();
        assert!(!raw.contains("on the stove"));
        assert!(!raw.contains("kettle"));
        drop(store);

        let reopened = EpisodicStore::open_granted(&path);
        assert!(reopened.recall("kettle").is_empty());
        assert!(!reopened.holds_text("on the stove"));
    }

    #[test]
    fn retract_on_memory_buffer_is_verifiable() {
        let mut store = EpisodicStore::memory(Consent::Grant);
        assert_eq!(
            store.remember("pin", "blue cup", Consent::Grant),
            Remember::Stored
        );
        assert!(store.retract("pin"));
        assert!(store.recall("pin").is_empty());
        assert!(!store.holds_text("blue cup"));
    }

    #[test]
    fn cap_enforcement_drops_oldest_and_compacts() {
        let dir = TempDir::new();
        let path = dir.jsonl();
        let mut store = EpisodicStore::open_with(&path, Consent::Grant, 3);
        for i in 0..5 {
            let key = format!("k{i}");
            let value = format!("value-{i}");
            assert_eq!(
                store.remember(&key, &value, Consent::Grant),
                Remember::Stored
            );
        }
        assert_eq!(store.live_count(), 3);
        assert!(store.recall("k0").is_empty());
        assert!(store.recall("k1").is_empty());
        assert_eq!(store.recall("k2")[0].value, "value-2");
        assert_eq!(store.recall("k4")[0].value, "value-4");
        let raw = fs::read_to_string(&path).expect("jsonl");
        let lines: Vec<_> = raw.lines().filter(|l| !l.is_empty()).collect();
        assert_eq!(lines.len(), 3);
        assert!(!raw.contains("value-0"));
        assert!(!raw.contains("value-1"));
    }

    #[test]
    fn cap_enforcement_on_memory_buffer() {
        let mut store = EpisodicStore::memory_with_cap(Consent::Grant, 2);
        assert_eq!(store.remember("a", "one", Consent::Grant), Remember::Stored);
        assert_eq!(store.remember("b", "two", Consent::Grant), Remember::Stored);
        assert_eq!(store.remember("c", "three", Consent::Grant), Remember::Stored);
        assert_eq!(store.live_count(), 2);
        assert!(store.recall("a").is_empty());
        assert_eq!(store.recall("b")[0].value, "two");
        assert_eq!(store.recall("c")[0].value, "three");
    }

    #[test]
    fn clear_all_empties_granted_store() {
        let dir = TempDir::new();
        let path = dir.jsonl();
        let mut store = EpisodicStore::open_granted(&path);
        store.remember("kettle", "on the stove", Consent::Grant);
        store.clear_all();
        assert_eq!(store.live_count(), 0);
        assert!(store.recall("kettle").is_empty());
        assert!(!store.holds_text("on the stove"));
        let raw = fs::read_to_string(&path).unwrap_or_default();
        assert!(raw.trim().is_empty());
    }

    #[test]
    fn denied_recall_does_not_read_existing_file() {
        let dir = TempDir::new();
        let path = dir.jsonl();
        {
            let mut store = EpisodicStore::open_granted(&path);
            store.remember("kettle", "on the stove", Consent::Grant);
        }
        let denied = EpisodicStore::open(&path);
        assert!(denied.recall("kettle").is_empty());
        assert_eq!(denied.live_count(), 0);
        let raw = fs::read_to_string(&path).expect("file remains");
        assert!(raw.contains("on the stove"));
    }

    #[test]
    fn withdraw_wipes_ram_and_grant_reloads() {
        let dir = TempDir::new();
        let path = dir.jsonl();
        let mut store = EpisodicStore::open_granted(&path);
        store.remember("kettle", "on the stove", Consent::Grant);
        store.set_consent(Consent::Deny);
        assert!(store.recall("kettle").is_empty());
        assert_eq!(store.live_count(), 0);
        store.set_consent(Consent::Grant);
        assert_eq!(store.recall("kettle")[0].value, "on the stove");
    }

    #[test]
    fn empty_and_oversize_writes_are_rejected() {
        let mut store = EpisodicStore::memory(Consent::Grant);
        assert_eq!(store.remember("  ", "x", Consent::Grant), Remember::Empty);
        assert_eq!(store.remember("k", "  ", Consent::Grant), Remember::Empty);
        let long_key = "k".repeat(MAX_KEY_BYTES + 1);
        assert_eq!(
            store.remember(&long_key, "v", Consent::Grant),
            Remember::TooLong
        );
        let long_value = "v".repeat(MAX_VALUE_BYTES + 1);
        assert_eq!(
            store.remember("k", &long_value, Consent::Grant),
            Remember::TooLong
        );
        assert_eq!(store.live_count(), 0);
    }

    #[test]
    fn default_path_stays_on_g_drive() {
        let path = default_store_path();
        let text = path.to_string_lossy();
        assert!(
            text.contains("galion") && text.ends_with("episodic.jsonl"),
            "{text}"
        );
        #[cfg(windows)]
        assert!(text.starts_with(r"G:\galion"));
        #[cfg(not(windows))]
        assert!(text.starts_with("/mnt/g/galion"));
    }
}
