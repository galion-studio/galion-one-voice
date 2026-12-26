// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Tokenize a turn. Lowercase, split on non-alphanumeric, drop a short
//! English stop list so topic overlap is content words.

/// Function words that do not count as topic.
const STOP: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "if", "then", "so", "to", "of", "in", "on", "at", "for",
    "from", "by", "with", "as", "is", "are", "was", "were", "be", "been", "being", "am", "do",
    "does", "did", "have", "has", "had", "i", "you", "he", "she", "it", "we", "they", "me", "him",
    "her", "us", "them", "my", "your", "his", "its", "our", "their", "this", "that", "these",
    "those", "there", "here", "what", "which", "who", "whom", "whose", "when", "where", "why",
    "how", "not", "no", "yes", "ok", "okay", "just", "very", "too", "also", "than", "into",
    "about", "up", "out", "over", "again", "can", "could", "would", "should", "will", "shall",
    "may", "might", "must", "im", "ive", "id", "youre", "youve", "dont", "doesnt", "didnt", "cant",
    "wont", "isnt", "arent", "wasnt", "werent",
];

/// Dead-end one-word replies. A question mark or a follow-up cue lifts the
/// penalty; these words alone close the turn.
const DEAD_END: &[&str] = &[
    "yes", "no", "ok", "okay", "sure", "yeah", "yep", "nope", "fine", "cool", "k", "uh", "um",
    "hmm", "right", "true", "false",
];

/// Phrases that keep the other person talking.
const HOOKS: &[&str] = &[
    "what about",
    "how about",
    "and you",
    "what do you",
    "how do you",
    "tell me",
    "want to",
    "have you",
    "do you",
    "would you",
    "could you",
    "did you",
    "are you",
    "why not",
    "go on",
    "and then",
];

/// Collapse whitespace and lowercase. Used for exact-repeat checks.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut gap = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            gap = !out.is_empty();
            continue;
        }
        if gap {
            out.push(' ');
            gap = false;
        }
        for lower in ch.to_lowercase() {
            out.push(lower);
        }
    }
    out
}

/// Whitespace word count. Empty text is 0.
pub fn word_count(text: &str) -> usize {
    text.split_whitespace().count()
}

/// Content tokens: alphanumeric runs, apostrophes stripped, stop words dropped.
pub fn content_tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                cur.push(lower);
            }
        } else if ch == '\'' || ch == '\u{2019}' {
            continue;
        } else if !cur.is_empty() {
            push_content(&mut tokens, &cur);
            cur.clear();
        }
    }
    if !cur.is_empty() {
        push_content(&mut tokens, &cur);
    }
    tokens
}

fn push_content(tokens: &mut Vec<String>, word: &str) {
    if word.is_empty() || STOP.iter().any(|s| *s == word) {
        return;
    }
    if tokens.iter().any(|t| t == word) {
        return;
    }
    tokens.push(word.to_string());
}

/// True when the reply asks or invites the next turn.
pub fn has_hook(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.ends_with('?') {
        return true;
    }
    let norm = normalize(trimmed);
    HOOKS.iter().any(|hook| norm.contains(hook))
}

/// True when the whole reply is one closing word.
pub fn is_dead_end(text: &str) -> bool {
    if word_count(text) != 1 {
        return false;
    }
    if has_hook(text) {
        return false;
    }
    let norm = normalize(text);
    let word = norm.trim_matches(|c: char| !c.is_alphanumeric());
    DEAD_END.iter().any(|d| *d == word)
}

/// Shared content tokens over the query length, in millipoints 0..=1000.
/// An empty query is neutral (500) so pacing and novelty decide.
pub fn coverage_milli(query: &[String], cand: &[String]) -> i32 {
    if query.is_empty() {
        return 500;
    }
    let mut hit = 0i32;
    for q in query {
        if cand.iter().any(|c| c == q) {
            hit += 1;
        }
    }
    (hit * 1000) / query.len() as i32
}

/// Jaccard overlap of two content-token sets, millipoints 0..=1000.
pub fn jaccard_milli(a: &[String], b: &[String]) -> i32 {
    if a.is_empty() && b.is_empty() {
        return 1000;
    }
    if a.is_empty() || b.is_empty() {
        return 0;
    }
    let mut inter = 0i32;
    for x in a {
        if b.iter().any(|y| y == x) {
            inter += 1;
        }
    }
    let union = (a.len() + b.len()) as i32 - inter;
    if union == 0 {
        1000
    } else {
        (inter * 1000) / union
    }
}
