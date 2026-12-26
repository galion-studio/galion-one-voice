// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Sentence and length caps for a spoken reply.
//!
//! A decimal (`3.5`) and a one-letter initial (`J.`) are not sentence ends.
//! The cap never adds a fact. It only keeps a prefix of text the card
//! already stored.

/// Longest prefix of `text` with at most `max_sentences` sentences.
/// Empty text stays empty. A budget of zero still keeps one sentence when
/// the text is non-empty.
pub fn cap_sentences(text: &str, max_sentences: u8) -> &str {
    if text.is_empty() {
        return text;
    }
    let budget = u32::from(max_sentences.max(1));
    let bytes = text.as_bytes();
    let mut seen = 0u32;
    let mut i = 0;
    while i < bytes.len() {
        if let Some(end) = sentence_end(bytes, i) {
            seen += 1;
            if seen >= budget {
                return text[..end].trim_end();
            }
            i = end;
            continue;
        }
        i += 1;
    }
    text
}

/// Cut `text` at the last space at or before `cap` characters. A single
/// word longer than the cap is kept whole: the composer does not invent a
/// hyphenation.
pub fn cap_chars(text: &str, cap: usize) -> &str {
    if text.chars().count() <= cap {
        return text;
    }
    let mut last_space = None;
    for (count, (idx, ch)) in text.char_indices().enumerate() {
        if count >= cap {
            break;
        }
        if ch.is_whitespace() {
            last_space = Some(idx);
        }
    }
    match last_space {
        Some(idx) if idx > 0 => text[..idx].trim_end(),
        _ => text,
    }
}

/// Add a final stop when the clause has none. Does not change a clause
/// that already ends in `.`, `!`, or `?`.
pub fn ensure_stop(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    match trimmed.chars().last() {
        Some('.' | '!' | '?') => trimmed.to_string(),
        _ => format!("{trimmed}."),
    }
}

fn is_stop(byte: u8) -> bool {
    matches!(byte, b'.' | b'!' | b'?')
}

fn is_closer(byte: u8) -> bool {
    matches!(byte, b'"' | b'\'' | b')' | b']' | b'}')
}

fn is_decimal(bytes: &[u8], i: usize) -> bool {
    bytes[i] == b'.'
        && i > 0
        && i + 1 < bytes.len()
        && bytes[i - 1].is_ascii_digit()
        && bytes[i + 1].is_ascii_digit()
}

fn is_initial(bytes: &[u8], i: usize) -> bool {
    bytes[i] == b'.'
        && i > 0
        && bytes[i - 1].is_ascii_alphabetic()
        && (i == 1 || !bytes[i - 2].is_ascii_alphabetic())
}

fn sentence_end(bytes: &[u8], i: usize) -> Option<usize> {
    if !is_stop(bytes[i]) || is_decimal(bytes, i) || is_initial(bytes, i) {
        return None;
    }
    let mut end = i + 1;
    while end < bytes.len() && is_closer(bytes[end]) {
        end += 1;
    }
    (end == bytes.len() || bytes[end].is_ascii_whitespace()).then_some(end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_sentence_cap_drops_the_third() {
        let text = "One. Two. Three.";
        assert_eq!(cap_sentences(text, 2), "One. Two.");
        assert_eq!(cap_sentences(text, 1), "One.");
    }

    #[test]
    fn decimal_is_not_a_sentence_end() {
        assert_eq!(cap_sentences("Depth is 3.5 km. Next.", 1), "Depth is 3.5 km.");
    }

    #[test]
    fn ensure_stop_adds_a_period() {
        assert_eq!(ensure_stop("Depth 10 km"), "Depth 10 km.");
        assert_eq!(ensure_stop("Depth 10 km."), "Depth 10 km.");
    }
}
