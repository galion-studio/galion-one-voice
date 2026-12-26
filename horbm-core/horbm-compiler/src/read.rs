// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Zero-copy view of a `.horbm` pack. Open maps the file; lookups slice it.

use std::fs::File;
use std::path::Path;

use memmap2::Mmap;
use sha2::{Digest, Sha256};

use crate::error::Error;
use crate::format::{
    flags_of, get_u16, get_u32, get_u64, kind_of, CHECKSUM_OFF, HEADER_LEN, MAGIC, PREFIX_LEN,
    RECORD_LEN, SOURCE_LEN, TOKEN_LEN, VERSION,
};
use crate::token::phrase_key;

/// Mapped pack. The view borrows the mapping.
pub struct MappedPack {
    map: Mmap,
}

impl MappedPack {
    /// Map `path` and check magic, version, layout, and SHA-256.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let file = File::open(path).map_err(|err| Error::io(path, err))?;
        // SAFETY: the file is opened read-only and the mapping is not mutated.
        let map = unsafe { Mmap::map(&file) }.map_err(|err| Error::io(path, err))?;
        Pack::parse(&map)?;
        Ok(Self { map })
    }

    pub fn view(&self) -> Result<Pack<'_>, Error> {
        Pack::parse(&self.map)
    }
}

/// Borrowed pack. String and posting lookups do not allocate.
#[derive(Clone, Copy, Debug)]
pub struct Pack<'a> {
    bytes: &'a [u8],
    record_count: u32,
    string_count: u32,
    prefix_count: u32,
    token_count: u32,
    posting_len: u32,
    source_count: u32,
    str_tab_off: usize,
    str_blob_off: usize,
    str_blob_len: usize,
    records_off: usize,
    prefix_off: usize,
    tokens_off: usize,
    postings_off: usize,
    sources_off: usize,
}

/// One record, with slices into the pack bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecordView<'a> {
    pub index: u32,
    pub id: &'a str,
    pub key: &'a str,
    pub text: &'a str,
    pub extra: &'a str,
    pub kind: u32,
    pub flags: u32,
    pub source: SourceView<'a>,
}

/// Provenance for one record.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceView<'a> {
    pub path: &'a str,
    pub line: u32,
    pub byte_off: u64,
    pub byte_len: u32,
    pub kind: u32,
}

impl<'a> Pack<'a> {
    /// Check a byte slice. Does not copy section tables.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, Error> {
        if bytes.len() < HEADER_LEN {
            return Err(Error::Truncated {
                need: HEADER_LEN,
                have: bytes.len(),
            });
        }
        if bytes[0..6] != MAGIC {
            return Err(Error::BadMagic);
        }
        let version = get_u16(bytes, 6);
        if version != VERSION {
            return Err(Error::UnsupportedVersion(version));
        }
        let header_len = get_u32(bytes, 12) as usize;
        if header_len != HEADER_LEN {
            return Err(Error::BadLayout(format!(
                "header_len is {header_len}, expected {HEADER_LEN}"
            )));
        }
        let file_len = get_u64(bytes, 40) as usize;
        if file_len != bytes.len() {
            return Err(Error::Truncated {
                need: file_len,
                have: bytes.len(),
            });
        }
        let digest = Sha256::digest(&bytes[HEADER_LEN..]);
        if digest.as_slice() != &bytes[CHECKSUM_OFF..CHECKSUM_OFF + 32] {
            return Err(Error::Checksum);
        }
        let pack = Self {
            bytes,
            record_count: get_u32(bytes, 16),
            string_count: get_u32(bytes, 20),
            prefix_count: get_u32(bytes, 24),
            token_count: get_u32(bytes, 28),
            posting_len: get_u32(bytes, 32),
            source_count: get_u32(bytes, 36),
            str_tab_off: get_u64(bytes, 48) as usize,
            str_blob_off: get_u64(bytes, 56) as usize,
            str_blob_len: get_u64(bytes, 64) as usize,
            records_off: get_u64(bytes, 72) as usize,
            prefix_off: get_u64(bytes, 80) as usize,
            tokens_off: get_u64(bytes, 88) as usize,
            postings_off: get_u64(bytes, 96) as usize,
            sources_off: get_u64(bytes, 104) as usize,
        };
        pack.check_layout()?;
        Ok(pack)
    }

    pub fn record_count(&self) -> u32 {
        self.record_count
    }

    pub fn record(&self, index: u32) -> Option<RecordView<'a>> {
        if index >= self.record_count {
            return None;
        }
        let off = self.records_off + index as usize * RECORD_LEN;
        let kind_flags = get_u32(self.bytes, off + 20);
        let source_id = get_u32(self.bytes, off + 16);
        Some(RecordView {
            index,
            id: self.string(get_u32(self.bytes, off))?,
            key: self.string(get_u32(self.bytes, off + 4))?,
            text: self.string(get_u32(self.bytes, off + 8))?,
            extra: self.string(get_u32(self.bytes, off + 12))?,
            kind: kind_of(kind_flags),
            flags: flags_of(kind_flags),
            source: self.source(source_id)?,
        })
    }

    pub fn source(&self, index: u32) -> Option<SourceView<'a>> {
        if index >= self.source_count {
            return None;
        }
        let off = self.sources_off + index as usize * SOURCE_LEN;
        Some(SourceView {
            path: self.string(get_u32(self.bytes, off))?,
            line: get_u32(self.bytes, off + 4),
            byte_off: get_u64(self.bytes, off + 8),
            byte_len: get_u32(self.bytes, off + 16),
            kind: get_u32(self.bytes, off + 20),
        })
    }

    /// First prefix entry whose key is >= `prefix`, then every key that
    /// starts with `prefix`. `prefix` is normalised with [`phrase_key`].
    pub fn prefix_hits(&self, prefix: &str) -> Vec<RecordView<'a>> {
        let key = phrase_key(prefix);
        if key.is_empty() {
            return Vec::new();
        }
        let mut lo = 0usize;
        let mut hi = self.prefix_count as usize;
        while lo < hi {
            let mid = (lo + hi) / 2;
            let mid_key = self.prefix_key(mid).unwrap_or("");
            if mid_key.as_bytes() < key.as_bytes() {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        let mut hits = Vec::new();
        for i in lo..self.prefix_count as usize {
            let Some(entry_key) = self.prefix_key(i) else {
                break;
            };
            if !entry_key.starts_with(&key) {
                break;
            }
            let rec = get_u32(self.bytes, self.prefix_off + i * PREFIX_LEN + 4);
            if let Some(view) = self.record(rec) {
                hits.push(view);
            }
        }
        hits
    }

    /// Record indexes posted for `token`. Empty when the token is absent.
    pub fn postings(&self, token: &str) -> Vec<u32> {
        let token = token.to_lowercase();
        let mut lo = 0usize;
        let mut hi = self.token_count as usize;
        while lo < hi {
            let mid = (lo + hi) / 2;
            let mid_tok = self.token_str(mid).unwrap_or("");
            match mid_tok.as_bytes().cmp(token.as_bytes()) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => {
                    let off = self.tokens_off + mid * TOKEN_LEN;
                    let start = get_u32(self.bytes, off + 4) as usize;
                    let len = get_u32(self.bytes, off + 8) as usize;
                    let mut out = Vec::with_capacity(len);
                    for i in 0..len {
                        out.push(get_u32(self.bytes, self.postings_off + (start + i) * 4));
                    }
                    return out;
                }
            }
        }
        Vec::new()
    }

    pub fn string(&self, id: u32) -> Option<&'a str> {
        if id >= self.string_count {
            return None;
        }
        let start = get_u32(self.bytes, self.str_tab_off + id as usize * 4) as usize;
        let end = get_u32(self.bytes, self.str_tab_off + (id as usize + 1) * 4) as usize;
        if end < start || end > self.str_blob_len {
            return None;
        }
        let slice = &self.bytes[self.str_blob_off + start..self.str_blob_off + end];
        std::str::from_utf8(slice).ok()
    }

    fn prefix_key(&self, index: usize) -> Option<&'a str> {
        let off = self.prefix_off + index * PREFIX_LEN;
        self.string(get_u32(self.bytes, off))
    }

    fn token_str(&self, index: usize) -> Option<&'a str> {
        let off = self.tokens_off + index * TOKEN_LEN;
        self.string(get_u32(self.bytes, off))
    }

    fn check_layout(&self) -> Result<(), Error> {
        let need = |off: usize, len: usize, name: &str| -> Result<(), Error> {
            let end = off.checked_add(len).ok_or_else(|| {
                Error::BadLayout(format!("{name} offset overflow"))
            })?;
            if end > self.bytes.len() {
                return Err(Error::Truncated {
                    need: end,
                    have: self.bytes.len(),
                });
            }
            Ok(())
        };
        need(
            self.str_tab_off,
            (self.string_count as usize + 1) * 4,
            "string table",
        )?;
        need(self.str_blob_off, self.str_blob_len, "string blob")?;
        need(
            self.records_off,
            self.record_count as usize * RECORD_LEN,
            "records",
        )?;
        need(
            self.prefix_off,
            self.prefix_count as usize * PREFIX_LEN,
            "prefix",
        )?;
        need(
            self.tokens_off,
            self.token_count as usize * TOKEN_LEN,
            "tokens",
        )?;
        need(
            self.postings_off,
            self.posting_len as usize * 4,
            "postings",
        )?;
        need(
            self.sources_off,
            self.source_count as usize * SOURCE_LEN,
            "sources",
        )?;
        if self.prefix_count != self.record_count {
            return Err(Error::BadLayout(
                "prefix_count must equal record_count".to_string(),
            ));
        }
        if self.source_count != self.record_count {
            return Err(Error::BadLayout(
                "source_count must equal record_count".to_string(),
            ));
        }
        Ok(())
    }
}
