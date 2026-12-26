// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! One inspectable record, plus filter and id-based diff.

use std::collections::{BTreeMap, BTreeSet};

/// One decompiled row. Every field is copied from the pack or dump.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub id: String,
    pub text: String,
    pub source: String,
    pub tags: Vec<String>,
    /// Original JSON object when the input stored one. Dump prefers this.
    pub json: Option<String>,
}

impl Record {
    pub fn new(
        id: impl Into<String>,
        text: impl Into<String>,
        source: impl Into<String>,
        tags: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            text: text.into(),
            source: source.into(),
            tags,
            json: None,
        }
    }

    /// Case-insensitive substring match on id, text, source, tags, or JSON.
    pub fn matches_filter(&self, filter: &str) -> bool {
        if filter.is_empty() {
            return true;
        }
        let needle = filter.to_ascii_lowercase();
        if contains_ci(&self.id, &needle)
            || contains_ci(&self.text, &needle)
            || contains_ci(&self.source, &needle)
        {
            return true;
        }
        if self.tags.iter().any(|tag| contains_ci(tag, &needle)) {
            return true;
        }
        self.json
            .as_deref()
            .map(|json| contains_ci(json, &needle))
            .unwrap_or(false)
    }

    /// Stable comparison key for diff: stored JSON if present, else fields.
    pub fn fingerprint(&self) -> String {
        if let Some(json) = &self.json {
            return json.clone();
        }
        format!(
            "{}\n{}\n{}\n{}",
            self.id,
            self.text,
            self.source,
            self.tags.join("\n")
        )
    }
}

fn contains_ci(hay: &str, needle_lower: &str) -> bool {
    hay.to_ascii_lowercase().contains(needle_lower)
}

/// Keep records whose fields contain `filter`, then apply `limit`.
pub fn filter_records<'a>(
    records: &'a [Record],
    filter: Option<&str>,
    limit: Option<usize>,
) -> Vec<&'a Record> {
    let mut out: Vec<&Record> = records
        .iter()
        .filter(|record| match filter {
            Some(f) if !f.is_empty() => record.matches_filter(f),
            _ => true,
        })
        .collect();
    if let Some(n) = limit {
        out.truncate(n);
    }
    out
}

/// Compare two packs by record id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffReport {
    pub added: Vec<String>,
    pub removed: Vec<String>,
    pub changed: Vec<String>,
    pub unchanged: usize,
}

impl DiffReport {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.changed.is_empty()
    }
}

/// Diff `left` against `right` by record id. Order of ids is sorted.
pub fn diff_packs(left: &[Record], right: &[Record]) -> DiffReport {
    let left_map = index_by_id(left);
    let right_map = index_by_id(right);
    let mut ids = BTreeSet::new();
    ids.extend(left_map.keys().cloned());
    ids.extend(right_map.keys().cloned());

    let mut added = Vec::new();
    let mut removed = Vec::new();
    let mut changed = Vec::new();
    let mut unchanged = 0usize;
    for id in ids {
        match (left_map.get(&id), right_map.get(&id)) {
            (None, Some(_)) => added.push(id),
            (Some(_), None) => removed.push(id),
            (Some(a), Some(b)) => {
                if a.fingerprint() == b.fingerprint() {
                    unchanged += 1;
                } else {
                    changed.push(id);
                }
            }
            (None, None) => {}
        }
    }
    DiffReport {
        added,
        removed,
        changed,
        unchanged,
    }
}

fn index_by_id(records: &[Record]) -> BTreeMap<String, &Record> {
    let mut map = BTreeMap::new();
    for record in records {
        map.insert(record.id.clone(), record);
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_matches_tag_and_limit_truncates() {
        let records = vec![
            Record::new(
                "kettle",
                "The kettle is on the hob.",
                "fixture",
                vec!["kitchen".into()],
            ),
            Record::new("here", "Right here.", "fixture", vec!["place".into()]),
        ];
        let hit = filter_records(&records, Some("kitchen"), None);
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].id, "kettle");
        let limited = filter_records(&records, None, Some(1));
        assert_eq!(limited.len(), 1);
        assert_eq!(limited[0].id, "kettle");
    }

    #[test]
    fn diff_reports_added_removed_changed() {
        let left = vec![
            Record::new("a", "one", "s", vec![]),
            Record::new("b", "two", "s", vec![]),
        ];
        let right = vec![
            Record::new("b", "TWO", "s", vec![]),
            Record::new("c", "three", "s", vec![]),
        ];
        let diff = diff_packs(&left, &right);
        assert_eq!(diff.removed, vec!["a".to_string()]);
        assert_eq!(diff.added, vec!["c".to_string()]);
        assert_eq!(diff.changed, vec!["b".to_string()]);
        assert_eq!(diff.unchanged, 0);
    }
}
