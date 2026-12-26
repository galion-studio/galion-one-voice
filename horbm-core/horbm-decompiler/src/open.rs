// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Detect pack kind and open bytes or a path.

use std::fs;
use std::path::Path;

use crate::error::DecompileError;
use crate::horbm::{hex32, inspect_horbm, MAGIC};
use crate::jsonl::parse_jsonl;
use crate::record::Record;
use crate::replies::{parse_replies_pack, REPLIES_MAGIC};

/// What the bytes are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackKind {
    Horbm,
    Replies,
    Jsonl,
}

impl PackKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Horbm => "horbm",
            Self::Replies => "replies.pack",
            Self::Jsonl => "jsonl",
        }
    }
}

/// An opened pack or dump, ready to inspect or dump.
#[derive(Clone, Debug)]
pub struct Pack {
    pub kind: PackKind,
    pub path: Option<String>,
    pub bytes: u64,
    pub version: Option<u32>,
    pub checksum: Option<String>,
    pub checksum_ok: Option<bool>,
    pub records: Vec<Record>,
}

impl Pack {
    pub fn record_count(&self) -> usize {
        self.records.len()
    }
}

/// Detect from magic bytes, then from a JSON-looking start.
pub fn detect_kind(bytes: &[u8], path: Option<&Path>) -> Result<PackKind, DecompileError> {
    if bytes.len() >= 6 && &bytes[0..6] == MAGIC {
        return Ok(PackKind::Horbm);
    }
    if bytes.len() >= 4 && &bytes[0..4] == REPLIES_MAGIC {
        return Ok(PackKind::Replies);
    }
    let start = skip_bom_ws(bytes);
    if start.first() == Some(&b'{') || start.first() == Some(&b'[') {
        return Ok(PackKind::Jsonl);
    }
    if let Some(path) = path {
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if name.ends_with(".horbm") {
            return Ok(PackKind::Horbm);
        }
        if name == "replies.pack" || name.ends_with(".pack") {
            return Ok(PackKind::Replies);
        }
        if name.ends_with(".jsonl") || name.ends_with(".json") {
            return Ok(PackKind::Jsonl);
        }
        return Err(DecompileError::UnknownFormat {
            path: path.display().to_string(),
        });
    }
    Err(DecompileError::UnknownFormat {
        path: "<bytes>".into(),
    })
}

/// Open a pack from bytes and require integrity. `path` is used only for
/// error text and kind hints.
pub fn open_bytes(bytes: &[u8], path: Option<&Path>) -> Result<Pack, DecompileError> {
    let pack = open_bytes_inspect(bytes, path)?;
    if pack.kind == PackKind::Horbm && pack.checksum_ok != Some(true) {
        let inspect = inspect_horbm(bytes)?;
        return Err(DecompileError::ChecksumMismatch {
            stored: hex32(&inspect.header.checksum),
            computed: hex32(&inspect.computed_checksum),
        });
    }
    Ok(pack)
}

/// Open a pack for `inspect`. A `.horbm` checksum mismatch is reported, not
/// treated as a hard fail, so the header and stats can still be printed.
pub fn open_bytes_inspect(bytes: &[u8], path: Option<&Path>) -> Result<Pack, DecompileError> {
    let kind = detect_kind(bytes, path)?;
    let path_label = path.map(|p| p.display().to_string());
    match kind {
        PackKind::Horbm => {
            let inspect = inspect_horbm(bytes)?;
            let records = match crate::horbm::parse_horbm(bytes) {
                Ok((_, records)) => records,
                Err(DecompileError::ChecksumMismatch { .. }) => {
                    crate::horbm::decode_horbm_records(bytes)?
                }
                Err(err) => return Err(err),
            };
            Ok(Pack {
                kind,
                path: path_label,
                bytes: bytes.len() as u64,
                version: Some(u32::from(inspect.header.version)),
                checksum: Some(hex32(&inspect.header.checksum)),
                checksum_ok: Some(inspect.checksum_ok),
                records,
            })
        }
        PackKind::Replies => {
            let (header, records) = parse_replies_pack(bytes)?;
            Ok(Pack {
                kind,
                path: path_label,
                bytes: bytes.len() as u64,
                version: Some(header.version),
                checksum: None,
                checksum_ok: None,
                records,
            })
        }
        PackKind::Jsonl => {
            let text = std::str::from_utf8(bytes).map_err(|_| DecompileError::BadUtf8 {
                field: "jsonl",
                index: 0,
            })?;
            let doc = parse_jsonl(text)?;
            Ok(Pack {
                kind,
                path: path_label,
                bytes: bytes.len() as u64,
                version: None,
                checksum: None,
                checksum_ok: None,
                records: doc.records,
            })
        }
    }
}

/// Read a file and open it. Integrity is required.
pub fn open_path(path: impl AsRef<Path>) -> Result<Pack, DecompileError> {
    let path = path.as_ref();
    let bytes = fs::read(path).map_err(|e| DecompileError::io(path, e))?;
    open_bytes(&bytes, Some(path))
}

/// Read a file for `inspect`. A checksum mismatch is reported on the pack.
pub fn open_path_inspect(path: impl AsRef<Path>) -> Result<Pack, DecompileError> {
    let path = path.as_ref();
    let bytes = fs::read(path).map_err(|e| DecompileError::io(path, e))?;
    open_bytes_inspect(&bytes, Some(path))
}

fn skip_bom_ws(bytes: &[u8]) -> &[u8] {
    let mut rest = bytes;
    if rest.starts_with(&[0xef, 0xbb, 0xbf]) {
        rest = &rest[3..];
    }
    while let Some((first, tail)) = rest.split_first() {
        if first.is_ascii_whitespace() {
            rest = tail;
        } else {
            break;
        }
    }
    rest
}

/// Inspect text: kind, sizes, checksum, record count. No record bodies.
pub fn inspect_text(pack: &Pack) -> String {
    let mut out = String::new();
    out.push_str(&format!("kind={}\n", pack.kind.as_str()));
    if let Some(path) = &pack.path {
        out.push_str(&format!("path={path}\n"));
    }
    out.push_str(&format!("bytes={}\n", pack.bytes));
    if let Some(version) = pack.version {
        out.push_str(&format!("version={version}\n"));
    }
    out.push_str(&format!("records={}\n", pack.record_count()));
    if let Some(sum) = &pack.checksum {
        out.push_str(&format!("sha256={sum}\n"));
    }
    if let Some(ok) = pack.checksum_ok {
        out.push_str(&format!("checksum_ok={ok}\n"));
    }
    let mut tags = std::collections::BTreeMap::<&str, usize>::new();
    let mut sources = std::collections::BTreeSet::<&str>::new();
    for record in &pack.records {
        if !record.source.is_empty() {
            sources.insert(record.source.as_str());
        }
        for tag in &record.tags {
            *tags.entry(tag.as_str()).or_insert(0) += 1;
        }
    }
    out.push_str(&format!("sources={}\n", sources.len()));
    out.push_str(&format!("tags={}\n", tags.len()));
    out
}

/// Verify text. `open_bytes` already checked integrity.
pub fn verify_text(pack: &Pack) -> String {
    let mut out = inspect_text(pack);
    out.push_str("verify=ok\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::horbm::encode_horbm;
    use crate::record::Record;
    use crate::replies::encode_replies_pack;

    #[test]
    fn detect_and_open_horbm_replies_and_jsonl() {
        let horbm = encode_horbm(&[Record::new(
            "kettle",
            "The kettle is on the hob.",
            "product-fixture",
            vec!["kitchen".into()],
        )])
        .unwrap();
        let pack = open_bytes(&horbm, None).unwrap();
        assert_eq!(pack.kind, PackKind::Horbm);
        assert_eq!(pack.records[0].id, "kettle");
        assert_eq!(pack.checksum_ok, Some(true));

        let replies = encode_replies_pack(&[vec![(3, "Right here.".into())]]).unwrap();
        let pack = open_bytes(&replies, None).unwrap();
        assert_eq!(pack.kind, PackKind::Replies);
        assert_eq!(pack.records[0].text, "Right here.");

        let jsonl = br#"{"id":"here","text":"Right here.","source":"product-fixture"}"#;
        let pack = open_bytes(jsonl, None).unwrap();
        assert_eq!(pack.kind, PackKind::Jsonl);
        assert_eq!(pack.records[0].id, "here");
    }
}
