// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Read local JSON knowledge cards and TSV `(prompt, reply)` pairs.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::error::Error;
use crate::format::{FLAG_BLOCKED, KIND_CARD, KIND_DIALOGUE};
use crate::token::phrase_key;

const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

/// One compiled row, still as owned strings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawRecord {
    pub id: String,
    pub key: String,
    pub text: String,
    pub extra: String,
    pub haystack: String,
    pub kind: u32,
    pub flags: u32,
    pub source_path: String,
    pub source_off: u64,
    pub source_len: u32,
    pub source_line: u32,
}

/// Load cards and/or dialogue directories. At least one directory is required.
pub fn load_inputs(cards: Option<&Path>, tsv: Option<&Path>) -> Result<Vec<RawRecord>, Error> {
    if cards.is_none() && tsv.is_none() {
        return Err(Error::Invalid(
            "need --cards DIR and/or --tsv DIR".to_string(),
        ));
    }
    let mut records = Vec::new();
    if let Some(dir) = cards {
        records.extend(load_cards(dir)?);
    }
    if let Some(dir) = tsv {
        records.extend(load_tsv_dir(dir)?);
    }
    if records.is_empty() {
        return Err(Error::Invalid(
            "no knowledge cards or dialogue pairs found".to_string(),
        ));
    }
    let mut seen = HashMap::<String, String>::new();
    for record in &records {
        if let Some(prev) = seen.insert(record.id.clone(), record.source_path.clone()) {
            return Err(Error::Invalid(format!(
                "duplicate id {} in {} and {}",
                record.id, prev, record.source_path
            )));
        }
    }
    records.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.id.cmp(&b.id)));
    Ok(records)
}

/// Parse one JSON card file already in memory. `rel` is the provenance path.
pub fn cards_from_json(rel: &str, bytes: &[u8]) -> Result<Vec<RawRecord>, Error> {
    let value: Value = serde_json::from_slice(bytes).map_err(|err| Error::Json {
        path: PathBuf::from(rel),
        message: err.to_string(),
    })?;
    let mut out = Vec::new();
    collect_cards(&value, rel, bytes, &mut out)?;
    Ok(out)
}

/// Parse TSV bytes. First line may be a `prompt` / `reply` header.
pub fn pairs_from_tsv(rel: &str, bytes: &[u8]) -> Result<Vec<RawRecord>, Error> {
    let text = std::str::from_utf8(bytes).map_err(|_| {
        Error::Invalid(format!("{rel}: TSV is not UTF-8"))
    })?;
    let mut out = Vec::new();
    let mut offset = 0usize;
    let mut line_no = 0u32;
    let mut header_checked = false;
    for line in text.split_inclusive('\n') {
        line_no += 1;
        let start = offset;
        offset += line.len();
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut cols = trimmed.splitn(3, '\t');
        let prompt = cols.next().unwrap_or("").trim();
        let reply = cols.next().unwrap_or("").trim();
        if !header_checked {
            header_checked = true;
            if prompt.eq_ignore_ascii_case("prompt") && reply.eq_ignore_ascii_case("reply") {
                continue;
            }
        }
        if prompt.is_empty() || reply.is_empty() {
            return Err(Error::Invalid(format!(
                "{rel}:{line_no}: TSV needs prompt and reply columns"
            )));
        }
        let id = format!("tsv:{rel}:{line_no}");
        let key = phrase_key(prompt);
        let haystack = format!("{prompt}\n{reply}");
        out.push(RawRecord {
            id,
            key: if key.is_empty() {
                phrase_key(&id_fallback(rel, line_no))
            } else {
                key
            },
            text: reply.to_string(),
            extra: prompt.to_string(),
            haystack,
            kind: KIND_DIALOGUE,
            flags: 0,
            source_path: rel.to_string(),
            source_off: start as u64,
            source_len: trimmed.len() as u32,
            source_line: line_no,
        });
    }
    Ok(out)
}

fn id_fallback(rel: &str, line_no: u32) -> String {
    format!("{rel}:{line_no}")
}

fn load_cards(dir: &Path) -> Result<Vec<RawRecord>, Error> {
    if !dir.is_dir() {
        return Err(Error::Invalid(format!(
            "cards path is not a directory: {}",
            dir.display()
        )));
    }
    let mut files = Vec::new();
    collect_files(dir, dir, "json", &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::new();
    for (rel, path) in files {
        let bytes = read_capped(&path)?;
        out.extend(cards_from_json(&rel, &bytes)?);
    }
    Ok(out)
}

fn load_tsv_dir(dir: &Path) -> Result<Vec<RawRecord>, Error> {
    if !dir.is_dir() {
        return Err(Error::Invalid(format!(
            "tsv path is not a directory: {}",
            dir.display()
        )));
    }
    let mut files = Vec::new();
    collect_files(dir, dir, "tsv", &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = Vec::new();
    for (rel, path) in files {
        let bytes = read_capped(&path)?;
        out.extend(pairs_from_tsv(&rel, &bytes)?);
    }
    Ok(out)
}

fn collect_files(
    root: &Path,
    dir: &Path,
    ext: &str,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), Error> {
    let entries = fs::read_dir(dir).map_err(|err| Error::io(dir, err))?;
    let mut kids: Vec<PathBuf> = entries
        .map(|entry| entry.map(|e| e.path()).map_err(|err| Error::io(dir, err)))
        .collect::<Result<_, _>>()?;
    kids.sort();
    for path in kids {
        if path.is_dir() {
            collect_files(root, &path, ext, out)?;
            continue;
        }
        let matches = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case(ext))
            .unwrap_or(false);
        if !matches {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        out.push((rel, path));
    }
    Ok(())
}

fn read_capped(path: &Path) -> Result<Vec<u8>, Error> {
    let meta = fs::metadata(path).map_err(|err| Error::io(path, err))?;
    if meta.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid(format!(
            "{}: file is larger than {MAX_FILE_BYTES} bytes",
            path.display()
        )));
    }
    fs::read(path).map_err(|err| Error::io(path, err))
}

fn collect_cards(
    value: &Value,
    rel: &str,
    bytes: &[u8],
    out: &mut Vec<RawRecord>,
) -> Result<(), Error> {
    match value {
        Value::Array(items) => {
            for item in items {
                collect_cards(item, rel, bytes, out)?;
            }
            Ok(())
        }
        Value::Object(map) => {
            if let Some(cards) = map.get("cards") {
                return collect_cards(cards, rel, bytes, out);
            }
            if let Some(record) = one_card(map, rel, bytes)? {
                out.push(record);
            }
            Ok(())
        }
        _ => Err(Error::Invalid(format!(
            "{rel}: card JSON must be an object or array"
        ))),
    }
}

fn one_card(
    obj: &serde_json::Map<String, Value>,
    rel: &str,
    bytes: &[u8],
) -> Result<Option<RawRecord>, Error> {
    let Some(id) = first_str(obj, &["id", "card_id"]).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let title = first_str(obj, &["title"]).unwrap_or_default();
    let summary = first_str(obj, &["summary", "gist"]).unwrap_or_default();
    let body = first_str(obj, &["body", "text"]).unwrap_or_default();
    let text = if !summary.is_empty() {
        summary.clone()
    } else {
        body.clone()
    };
    if text.is_empty() {
        return Err(Error::Invalid(format!(
            "{rel}: card {id} has empty summary and body"
        )));
    }
    let aliases = string_list(obj.get("aliases"));
    let tags = string_list(obj.get("tags"));
    let extra = aliases.join("\n");
    let mut haystack = format!("{id}\n{title}\n{summary}\n{body}");
    for alias in &aliases {
        haystack.push('\n');
        haystack.push_str(alias);
    }
    for tag in &tags {
        haystack.push('\n');
        haystack.push_str(tag);
    }
    let research_only = matches!(obj.get("research_only"), Some(Value::Bool(true)));
    let not_for = string_list(obj.get("not_for"));
    let blocked = research_only || not_for.iter().any(|item| item == "answer");
    let key_src = if !title.is_empty() { title.as_str() } else { id.as_str() };
    let key = phrase_key(key_src);
    let (source_off, source_len) = json_span(bytes, &id);
    Ok(Some(RawRecord {
        id,
        key: if key.is_empty() {
            phrase_key(key_src)
        } else {
            key
        },
        text,
        extra,
        haystack,
        kind: KIND_CARD,
        flags: if blocked { FLAG_BLOCKED } else { 0 },
        source_path: rel.to_string(),
        source_off,
        source_len,
        source_line: 0,
    }))
}

fn first_str(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(value) = obj.get(*key).and_then(|v| v.as_str()) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| item.as_str())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Byte offset of the `"id"` field for this card, else the whole file.
fn json_span(bytes: &[u8], id: &str) -> (u64, u32) {
    let needle = format!("\"{id}\"");
    if let Some(pos) = find_bytes(bytes, needle.as_bytes()) {
        let start = pos as u64;
        let len = (bytes.len() - pos) as u32;
        (start, len)
    } else {
        (0, bytes.len() as u32)
    }
}

fn find_bytes(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|window| window == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_card_reads_title_and_summary() {
        let json = br#"{
            "id": "fixture-kettle",
            "title": "The kettle is on the hob.",
            "summary": "The kettle is on the hob.",
            "body": "The kettle is on the hob.",
            "aliases": ["kettle"]
        }"#;
        let cards = cards_from_json("kettle.json", json).unwrap();
        assert_eq!(cards.len(), 1);
        assert_eq!(cards[0].id, "fixture-kettle");
        assert_eq!(cards[0].text, "The kettle is on the hob.");
        assert_eq!(cards[0].kind, KIND_CARD);
        assert!(cards[0].source_off > 0);
    }

    #[test]
    fn tsv_pair_keeps_prompt_and_reply() {
        let tsv = b"prompt\treply\nhello there\thi\n";
        let rows = pairs_from_tsv("pairs.tsv", tsv).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].extra, "hello there");
        assert_eq!(rows[0].text, "hi");
        assert_eq!(rows[0].kind, KIND_DIALOGUE);
        assert_eq!(rows[0].source_line, 2);
    }
}
