// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Strip markdown noise, URLs, and citation brackets from spoken prose.
//!
//! URLs and citation markers are collected for the provenance panel. They
//! are not left in the spoken string. Cleaning does not add words.

/// Spoken text plus the markers removed from it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cleaned {
    pub text: String,
    pub urls: Vec<String>,
    pub citations: Vec<String>,
}

/// Clean one card field for speech. Order is stable: URLs and citations
/// appear in the order they were found.
pub fn clean_prose(raw: &str) -> Cleaned {
    let chars: Vec<char> = raw.chars().collect();
    let mut i = 0;
    let mut out = String::new();
    let mut urls = Vec::new();
    let mut citations = Vec::new();
    let mut at_line_start = true;

    while i < chars.len() {
        if at_line_start {
            i = skip_line_prefix(&chars, i);
            at_line_start = false;
            if i >= chars.len() {
                break;
            }
        }

        if chars[i] == '\n' || chars[i] == '\r' {
            if !out.ends_with(' ') && !out.is_empty() {
                out.push(' ');
            }
            if chars[i] == '\r' && i + 1 < chars.len() && chars[i + 1] == '\n' {
                i += 2;
            } else {
                i += 1;
            }
            at_line_start = true;
            continue;
        }

        if starts_with_image(&chars, i) {
            if let Some((alt, url, next)) = read_image(&chars, i) {
                push_url(&mut urls, url);
                push_clean_fragment(&mut out, &alt);
                i = next;
                continue;
            }
        }

        if chars[i] == '[' {
            if let Some((label, url, next)) = read_md_link(&chars, i) {
                push_url(&mut urls, url);
                push_clean_fragment(&mut out, &label);
                i = next;
                continue;
            }
            if let Some((cite, next)) = read_citation(&chars, i) {
                push_unique(&mut citations, cite);
                i = next;
                continue;
            }
        }

        if let Some((url, next)) = read_bare_url(&chars, i) {
            push_url(&mut urls, url);
            i = next;
            continue;
        }

        if is_md_marker(chars[i]) {
            i += 1;
            continue;
        }

        out.push(chars[i]);
        i += 1;
    }

    Cleaned {
        text: tidy_punct(&collapse_ws(&out)),
        urls,
        citations,
    }
}

fn skip_line_prefix(chars: &[char], mut i: usize) -> usize {
    while i < chars.len() && (chars[i] == ' ' || chars[i] == '\t') {
        i += 1;
    }
    while i < chars.len() && chars[i] == '#' {
        i += 1;
    }
    if i < chars.len() && chars[i] == ' ' {
        i += 1;
    }
    if i + 1 < chars.len()
        && matches!(chars[i], '-' | '*' | '+')
        && (chars[i + 1] == ' ' || chars[i + 1] == '\t')
    {
        i += 2;
    }
    i
}

fn starts_with_image(chars: &[char], i: usize) -> bool {
    chars[i] == '!' && i + 1 < chars.len() && chars[i + 1] == '['
}

fn read_image(chars: &[char], i: usize) -> Option<(String, String, usize)> {
    let (label, url, next) = read_md_link(chars, i + 1)?;
    Some((label, url, next))
}

fn read_md_link(chars: &[char], i: usize) -> Option<(String, String, usize)> {
    if chars.get(i) != Some(&'[') {
        return None;
    }
    let close = find_char(chars, i + 1, ']')?;
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = find_char(chars, close + 2, ')')?;
    let label: String = chars[i + 1..close].iter().collect();
    let url: String = chars[close + 2..end].iter().collect();
    let url = url.trim().to_string();
    if url.is_empty() {
        return None;
    }
    Some((label, url, end + 1))
}

fn read_citation(chars: &[char], i: usize) -> Option<(String, usize)> {
    if chars.get(i) != Some(&'[') {
        return None;
    }
    let close = find_char(chars, i + 1, ']')?;
    if close == i + 1 {
        return None;
    }
    let inner: String = chars[i + 1..close].iter().collect();
    if !is_citation_inner(&inner) {
        return None;
    }
    Some((format!("[{inner}]"), close + 1))
}

fn is_citation_inner(inner: &str) -> bool {
    let trimmed = inner.trim();
    if trimmed.is_empty() || trimmed.len() > 40 {
        return false;
    }
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "citation needed" | "source" | "sources" | "note" | "notes" | "ref" | "refs"
    ) || (trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == ' ')
        && trimmed.chars().any(|c| c.is_ascii_digit()))
}

fn read_bare_url(chars: &[char], i: usize) -> Option<(String, usize)> {
    let rest: String = chars[i..].iter().collect();
    let lower = rest.to_ascii_lowercase();
    let scheme = if lower.starts_with("https://") {
        8
    } else if lower.starts_with("http://") {
        7
    } else {
        return None;
    };
    let mut end = scheme;
    let bytes: Vec<char> = rest.chars().collect();
    while end < bytes.len() {
        let c = bytes[end];
        if c.is_whitespace() || matches!(c, ')' | ']' | '>' | '"' | '\'') {
            break;
        }
        end += 1;
    }
    while end > scheme && matches!(bytes[end - 1], '.' | ',' | ';' | ':') {
        end -= 1;
    }
    if end <= scheme {
        return None;
    }
    let url: String = bytes[..end].iter().collect();
    Some((url, i + end))
}

fn is_md_marker(c: char) -> bool {
    matches!(c, '*' | '`' | '~')
}

fn find_char(chars: &[char], from: usize, want: char) -> Option<usize> {
    chars[from..]
        .iter()
        .position(|&c| c == want)
        .map(|off| from + off)
}

fn push_url(urls: &mut Vec<String>, url: String) {
    push_unique(urls, url);
}

fn push_unique(out: &mut Vec<String>, item: String) {
    if item.is_empty() {
        return;
    }
    if !out.iter().any(|have| have == &item) {
        out.push(item);
    }
}

fn push_clean_fragment(out: &mut String, fragment: &str) {
    let cleaned = clean_prose(fragment);
    if cleaned.text.is_empty() {
        return;
    }
    if !out.is_empty() && !out.ends_with(' ') {
        out.push(' ');
    }
    out.push_str(&cleaned.text);
}

fn tidy_punct(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == ' '
            && i + 1 < chars.len()
            && matches!(chars[i + 1], '.' | ',' | ';' | ':' | '!' | '?')
        {
            i += 1;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn collapse_ws(raw: &str) -> String {
    let mut out = String::new();
    let mut space = true;
    for ch in raw.chars() {
        if ch.is_whitespace() {
            if !space {
                out.push(' ');
                space = true;
            }
        } else {
            out.push(ch);
            space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// True when the cleaned field is empty, punctuation-only, or a JSON dump.
pub fn unspeakable(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return true;
    }
    if looks_like_json(trimmed) {
        return true;
    }
    !trimmed.chars().any(|c| c.is_alphanumeric())
}

fn looks_like_json(text: &str) -> bool {
    let bytes = text.as_bytes();
    (bytes.first() == Some(&b'{') && bytes.last() == Some(&b'}'))
        || (bytes.first() == Some(&b'[') && bytes.last() == Some(&b']'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_bold_url_and_citation() {
        let cleaned =
            clean_prose("The **kettle** is on the hob [1]. See https://example.invalid/kettle");
        assert_eq!(cleaned.text, "The kettle is on the hob. See");
        assert_eq!(cleaned.urls, vec!["https://example.invalid/kettle"]);
        assert_eq!(cleaned.citations, vec!["[1]"]);
    }

    #[test]
    fn keeps_markdown_link_label() {
        let cleaned = clean_prose("Read [the note](https://example.invalid/note) next.");
        assert_eq!(cleaned.text, "Read the note next.");
        assert_eq!(cleaned.urls, vec!["https://example.invalid/note"]);
    }

    #[test]
    fn json_object_is_unspeakable() {
        assert!(unspeakable("{\"title\":\"x\"}"));
        assert!(unspeakable("[]"));
        assert!(!unspeakable("The kettle is on the hob."));
    }
}
