// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! JSONL and Markdown dumps of decompiled records.

use serde_json::{json, Value};

use crate::record::Record;

/// Output format for `dump`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DumpFormat {
    Jsonl,
    Markdown,
}

impl DumpFormat {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "jsonl" | "json" => Some(Self::Jsonl),
            "md" | "markdown" => Some(Self::Markdown),
            _ => None,
        }
    }
}

/// One JSON object per record. Original JSON is kept when the pack stored it.
pub fn dump_jsonl(records: &[&Record]) -> String {
    let mut out = String::new();
    for record in records {
        out.push_str(&record_json(record));
        out.push('\n');
    }
    out
}

/// Human-readable Markdown with id, source, tags, and text.
pub fn dump_markdown(records: &[&Record], title: &str) -> String {
    let mut out = String::new();
    out.push_str("# ");
    out.push_str(title);
    out.push_str("\n\n");
    out.push_str(&format!("{} records\n", records.len()));
    for record in records {
        out.push_str("\n## ");
        out.push_str(&record.id);
        out.push('\n');
        if !record.source.is_empty() {
            out.push_str("- source: ");
            out.push_str(&record.source);
            out.push('\n');
        }
        if !record.tags.is_empty() {
            out.push_str("- tags: ");
            out.push_str(&record.tags.join(", "));
            out.push('\n');
        }
        out.push('\n');
        out.push_str(&record.text);
        out.push('\n');
    }
    out
}

fn record_json(record: &Record) -> String {
    if let Some(raw) = &record.json {
        if serde_json::from_str::<Value>(raw).is_ok() {
            return raw.clone();
        }
    }
    json!({
        "id": record.id,
        "text": record.text,
        "source": record.source,
        "tags": record.tags,
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::Record;

    #[test]
    fn markdown_lists_id_source_and_tags() {
        let record = Record::new(
            "kettle",
            "The kettle is on the hob.",
            "product-fixture",
            vec!["kitchen".into()],
        );
        let md = dump_markdown(&[&record], "pack");
        assert!(md.contains("## kettle"));
        assert!(md.contains("source: product-fixture"));
        assert!(md.contains("tags: kitchen"));
        assert!(md.contains("The kettle is on the hob."));
    }

    #[test]
    fn jsonl_keeps_original_object() {
        let mut record = Record::new("here", "Right here.", "product-fixture", vec![]);
        record.json = Some(r#"{"id":"here","text":"Right here.","extra":true}"#.into());
        let line = dump_jsonl(&[&record]);
        assert!(line.contains("\"extra\":true"));
    }
}
