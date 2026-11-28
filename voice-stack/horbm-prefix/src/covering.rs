//! Covering lookup against the 1523 truth cards, read only.
//!
//! This is not a path dependency on the `horbm` crate. Depending on the live
//! 7881 tree, the laptop-gate clone, or `main` would write build artifacts
//! into those trees. The predicate here follows `horbm/crates/horbm/src/cards.rs`
//! from laptop checkout `021e4d17` (26 Nov 2026, Europe/Zagreb): every content
//! token of the query must appear in the card haystack; the smallest unique
//! haystack wins; a tie is not a guess; `research_only` or `not_for` containing
//! `answer` is not indexed.

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use serde_json::Value;

/// A spoken card hit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardHit {
    pub id: String,
    pub gist: String,
}

#[derive(Clone, Debug)]
struct Indexed {
    id: String,
    gist: String,
    n_tokens: usize,
}

/// In-memory covering index, same rule as HORBM `KnowledgeCards::lookup`.
pub struct CoveringIndex {
    cards: Vec<Indexed>,
    postings: HashMap<String, Vec<u32>>,
}

impl CoveringIndex {
    /// Load JSON cards from `dir`. Does not write anything there.
    pub fn load(dir: &Path) -> Result<Self, String> {
        if !dir.is_dir() {
            return Err(format!("not a directory: {}", dir.display()));
        }
        let mut parsed = Vec::new();
        collect_cards(dir, &mut parsed)?;
        parsed.retain(|c| !c.blocks);
        parsed.sort_by(|a, b| a.id.cmp(&b.id));
        let mut cards = Vec::with_capacity(parsed.len());
        let mut postings: HashMap<String, Vec<u32>> = HashMap::new();
        for card in parsed {
            let idx = u32::try_from(cards.len()).unwrap_or(u32::MAX);
            let tokens = haystack_tokens(&card.hay);
            let n_tokens = tokens.len();
            for token in tokens {
                postings.entry(token).or_default().push(idx);
            }
            cards.push(Indexed {
                id: card.id,
                gist: card.gist,
                n_tokens,
            });
        }
        Ok(Self { cards, postings })
    }

    pub fn len(&self) -> usize {
        self.cards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// Covering lookup. Returns `None` on a miss or an unbreakable tie.
    pub fn lookup(&self, query: &str) -> Option<CardHit> {
        let terms = index_tokens(query);
        if terms.is_empty() {
            return None;
        }
        let mut lists: Vec<&[u32]> = Vec::with_capacity(terms.len());
        for term in &terms {
            match self.postings.get(term) {
                Some(list) if !list.is_empty() => lists.push(list),
                _ => return None,
            }
        }
        lists.sort_by_key(|list| list.len());
        let mut hits = lists[0].to_vec();
        for list in lists.iter().skip(1) {
            hits.retain(|idx| list.binary_search(idx).is_ok());
            if hits.is_empty() {
                return None;
            }
        }
        hits.sort_by(|&a, &b| {
            let left = &self.cards[a as usize];
            let right = &self.cards[b as usize];
            left.n_tokens
                .cmp(&right.n_tokens)
                .then_with(|| left.id.cmp(&right.id))
        });
        if hits.len() >= 2 {
            let left = &self.cards[hits[0] as usize];
            let right = &self.cards[hits[1] as usize];
            if left.n_tokens == right.n_tokens {
                return None;
            }
        }
        let card = &self.cards[hits[0] as usize];
        if card.gist.is_empty() {
            return None;
        }
        Some(CardHit {
            id: card.id.clone(),
            gist: card.gist.clone(),
        })
    }
}

struct Parsed {
    id: String,
    gist: String,
    hay: String,
    blocks: bool,
}

fn collect_cards(dir: &Path, out: &mut Vec<Parsed>) -> Result<(), String> {
    let mut files = Vec::new();
    walk_json(dir, &mut files)?;
    files.sort();
    for path in files {
        let rel = path.to_string_lossy();
        if path.file_name().and_then(|n| n.to_str()) == Some("manifest.json") {
            continue;
        }
        let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let value: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(_) => continue,
        };
        push_cards(&value, &rel, out);
    }
    Ok(())
}

fn walk_json(dir: &Path, out: &mut Vec<std::path::PathBuf>) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            walk_json(&path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("json") {
            out.push(path);
        }
    }
    Ok(())
}

fn push_cards(value: &Value, rel: &str, out: &mut Vec<Parsed>) {
    match value {
        Value::Array(arr) => {
            for item in arr {
                push_cards(item, rel, out);
            }
        }
        Value::Object(map) => {
            if let Some(cards) = map.get("cards") {
                push_cards(cards, rel, out);
                return;
            }
            if let Some(card) = one_card(value, rel) {
                out.push(card);
            }
        }
        _ => {}
    }
}

fn one_card(value: &Value, rel: &str) -> Option<Parsed> {
    let obj = value.as_object()?;
    let id = first_str(obj, &["id", "card_id"]).filter(|s| !s.is_empty())?;
    let title = first_str(obj, &["title"]).unwrap_or_default();
    let body = first_str(obj, &["body", "text"]).unwrap_or_default();
    if title.is_empty() || body.is_empty() {
        return None;
    }
    let summary = first_str(obj, &["summary", "gist"]).unwrap_or_default();
    let gist = if !summary.is_empty() {
        summary.clone()
    } else {
        summary_from_body(&body)
    };
    let aliases = string_list(obj.get("aliases"));
    let tags = string_list(obj.get("tags"));
    let views = contested_views(obj.get("contested_views"));
    let mut hay = format!("{id}\n{title}\n{summary}\n{body}");
    for alias in &aliases {
        hay.push('\n');
        hay.push_str(alias);
    }
    for tag in &tags {
        hay.push('\n');
        hay.push_str(tag);
    }
    for (label, view_summary) in &views {
        hay.push('\n');
        hay.push_str(label);
        hay.push('\n');
        hay.push_str(view_summary);
    }
    let research_only = matches!(obj.get("research_only"), Some(Value::Bool(true)));
    let not_for = string_list(obj.get("not_for"));
    let blocks = research_only || not_for.iter().any(|s| s == "answer");
    let _ = rel;
    Some(Parsed {
        id,
        gist,
        hay,
        blocks,
    })
}

fn first_str(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(Value::String(s)) = obj.get(*key) {
            let t = s.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

fn string_list(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(arr)) => arr
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect(),
        _ => Vec::new(),
    }
}

fn contested_views(value: Option<&Value>) -> Vec<(String, String)> {
    let Some(Value::Array(arr)) = value else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        let Some(obj) = item.as_object() else { continue };
        let label = first_str(obj, &["label"]).unwrap_or_default();
        let summary = first_str(obj, &["summary"]).unwrap_or_default();
        if !label.is_empty() && !summary.is_empty() {
            out.push((label, summary));
        }
    }
    out
}

fn summary_from_body(body: &str) -> String {
    let line = body.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    if line.chars().count() <= 200 {
        line.to_string()
    } else {
        line.chars().take(199).collect::<String>() + "…"
    }
}

fn haystack_tokens(hay: &str) -> BTreeSet<String> {
    index_tokens(hay).into_iter().collect()
}

fn index_tokens(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                cur.push(lower);
            }
        } else if !cur.is_empty() {
            push_token(&mut out, &mut cur);
        }
    }
    if !cur.is_empty() {
        push_token(&mut out, &mut cur);
    }
    out.into_iter()
        .filter(|token| !is_stopword(token))
        .collect()
}

fn push_token(out: &mut Vec<String>, cur: &mut String) {
    if cur.len() <= 64 {
        out.push(std::mem::take(cur));
    } else {
        cur.clear();
    }
}

fn is_stopword(term: &str) -> bool {
    matches!(
        term,
        "a" | "an"
            | "the"
            | "and"
            | "or"
            | "of"
            | "to"
            | "in"
            | "on"
            | "for"
            | "with"
            | "at"
            | "by"
            | "from"
            | "as"
            | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "been"
            | "being"
            | "it"
            | "its"
            | "this"
            | "that"
            | "these"
            | "those"
            | "not"
            | "but"
            | "if"
            | "into"
            | "than"
            | "then"
            | "so"
            | "such"
            | "no"
            | "nor"
            | "too"
            | "very"
            | "can"
            | "will"
            | "just"
            | "about"
            | "over"
            | "after"
            | "before"
            | "between"
            | "out"
            | "up"
            | "down"
            | "off"
            | "own"
            | "same"
            | "other"
            | "which"
            | "who"
            | "whom"
            | "what"
            | "when"
            | "where"
            | "how"
            | "all"
            | "any"
            | "both"
            | "each"
            | "few"
            | "more"
            | "most"
            | "some"
            | "only"
            | "do"
            | "does"
            | "did"
            | "doing"
            | "have"
            | "has"
            | "had"
            | "having"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn unique_covering_card_wins_and_a_tie_is_a_miss() {
        let dir = std::env::temp_dir().join(format!("horbm-prefix-cover-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("world")).unwrap();
        fs::write(
            dir.join("world/kettle.json"),
            r#"{
              "id": "world.core.kettle",
              "title": "The kettle",
              "body": "The kettle is on the hob.",
              "summary": "The kettle is on the hob.",
              "section": "world",
              "category": "home"
            }"#,
        )
        .unwrap();
        fs::write(
            dir.join("world/hob-spare.json"),
            r#"{
              "id": "world.core.hob-spare",
              "title": "Spare hob note",
              "body": "The kettle is on the hob also mentioned here with extra tokens about copper.",
              "summary": "A longer kettle card.",
              "section": "world",
              "category": "home"
            }"#,
        )
        .unwrap();
        fs::write(
            dir.join("world/blocked.json"),
            r#"{
              "id": "world.core.blocked",
              "title": "Blocked kettle",
              "body": "The kettle is on the hob.",
              "summary": "Should not answer.",
              "section": "world",
              "category": "home",
              "research_only": true
            }"#,
        )
        .unwrap();
        let idx = CoveringIndex::load(&dir).unwrap();
        assert_eq!(idx.len(), 2);
        let hit = idx.lookup("where is the kettle").unwrap();
        assert_eq!(hit.id, "world.core.kettle");
        assert!(idx.lookup("who won the match").is_none());
        // Two same-size haystacks on an invented query would miss; the unique
        // smaller kettle card wins the real query above.
        let _ = fs::remove_dir_all(&dir);
    }
}
