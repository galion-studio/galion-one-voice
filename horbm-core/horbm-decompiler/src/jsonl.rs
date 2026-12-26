// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! JSONL and JSON-array dumps. One object is one record.

use serde_json::Value;

use crate::error::DecompileError;
use crate::record::Record;

/// Parsed JSONL dump.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonlDoc {
    pub records: Vec<Record>,
}

/// Parse a JSONL dump, a single JSON object, or a JSON array of objects.
pub fn parse_jsonl(text: &str) -> Result<JsonlDoc, DecompileError> {
    let trimmed = text.strip_prefix('\u{feff}').unwrap_or(text).trim();
    if trimmed.is_empty() {
        return Ok(JsonlDoc {
            records: Vec::new(),
        });
    }
    if trimmed.starts_with('[') {
        return parse_array(trimmed);
    }
    if trimmed.starts_with('{') && !trimmed.contains('\n') {
        let record = record_from_json(trimmed, 1)?;
        return Ok(JsonlDoc {
            records: vec![record],
        });
    }
    let mut records = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line_no = i + 1;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        records.push(record_from_json(line, line_no)?);
    }
    reject_duplicate_ids(&records)?;
    Ok(JsonlDoc { records })
}

fn parse_array(text: &str) -> Result<JsonlDoc, DecompileError> {
    let value: Value = serde_json::from_str(text).map_err(|e| DecompileError::Json {
        line: 1,
        message: e.to_string(),
    })?;
    let Some(rows) = value.as_array() else {
        return Err(DecompileError::Json {
            line: 1,
            message: "expected a JSON array".into(),
        });
    };
    let mut records = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let raw = serde_json::to_string(row).map_err(|e| DecompileError::Json {
            line: i + 1,
            message: e.to_string(),
        })?;
        records.push(record_from_value(row, &raw, i + 1)?);
    }
    reject_duplicate_ids(&records)?;
    Ok(JsonlDoc { records })
}

fn record_from_json(line: &str, line_no: usize) -> Result<Record, DecompileError> {
    let value: Value = serde_json::from_str(line).map_err(|e| DecompileError::Json {
        line: line_no,
        message: e.to_string(),
    })?;
    record_from_value(&value, line, line_no)
}

fn record_from_value(value: &Value, raw: &str, line_no: usize) -> Result<Record, DecompileError> {
    let Some(obj) = value.as_object() else {
        return Err(DecompileError::Json {
            line: line_no,
            message: "expected a JSON object".into(),
        });
    };
    let id = first_string(obj, &["id", "record_id", "card_id", "item_id"])
        .unwrap_or_else(|| format!("line-{line_no}"));
    if id.is_empty() {
        return Err(DecompileError::EmptyId { index: line_no });
    }
    let text = first_string(obj, &["text", "body", "clause", "reply"]).unwrap_or_default();
    let source = source_of(obj);
    let tags = tags_of(obj);
    Ok(Record {
        id,
        text,
        source,
        tags,
        json: Some(raw.to_string()),
    })
}

fn first_string(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(Value::String(s)) = obj.get(*key) {
            if !s.is_empty() {
                return Some(s.clone());
            }
        }
    }
    None
}

fn source_of(obj: &serde_json::Map<String, Value>) -> String {
    if let Some(s) = first_string(obj, &["source", "provenance"]) {
        return s;
    }
    if let Some(Value::Array(rows)) = obj.get("sources") {
        let mut parts = Vec::new();
        for row in rows {
            if let Some(map) = row.as_object() {
                if let Some(Value::String(title)) = map.get("title") {
                    parts.push(title.clone());
                    continue;
                }
            }
            if let Some(s) = row.as_str() {
                parts.push(s.to_string());
            }
        }
        if !parts.is_empty() {
            return parts.join("; ");
        }
    }
    String::new()
}

fn tags_of(obj: &serde_json::Map<String, Value>) -> Vec<String> {
    match obj.get("tags") {
        Some(Value::Array(rows)) => rows
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect(),
        Some(Value::String(s)) if !s.is_empty() => s
            .split(',')
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect(),
        _ => Vec::new(),
    }
}

fn reject_duplicate_ids(records: &[Record]) -> Result<(), DecompileError> {
    let mut seen = std::collections::BTreeSet::new();
    for record in records {
        if !seen.insert(record.id.clone()) {
            return Err(DecompileError::DuplicateId(record.id.clone()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jsonl_reads_id_text_source_and_tags() {
        let dump = concat!(
            r#"{"id":"kettle","text":"The kettle is on the hob.","source":"product-fixture","tags":["kitchen"]}"#,
            "\n",
            r#"{"id":"here","body":"Right here.","provenance":"product-fixture","tags":"place"}"#,
            "\n",
        );
        let doc = parse_jsonl(dump).unwrap();
        assert_eq!(doc.records.len(), 2);
        assert_eq!(doc.records[0].id, "kettle");
        assert_eq!(doc.records[1].text, "Right here.");
        assert_eq!(doc.records[1].tags, vec!["place".to_string()]);
        assert_eq!(doc.records[1].source, "product-fixture");
    }

    #[test]
    fn json_array_dump_is_accepted() {
        let dump = r#"[{"id":"here","text":"Right here.","source":"product-fixture"}]"#;
        let doc = parse_jsonl(dump).unwrap();
        assert_eq!(doc.records[0].id, "here");
    }
}
