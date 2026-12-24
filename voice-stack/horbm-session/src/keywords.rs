// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Lowercase tokens and content-word keywords. No model.

/// Spoken miss from `LOCKS.toml` `[horbm] miss`.
pub const MISS_REPLY: &str = "I don't know.";

/// Lowercase, apostrophes dropped, other punctuation to spaces.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut pending_space = false;
    for ch in text.chars() {
        if ch == '\'' || ch == '\u{2019}' {
            continue;
        }
        if ch.is_alphanumeric() {
            if pending_space && !out.is_empty() {
                out.push(' ');
            }
            pending_space = false;
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
        } else {
            pending_space = true;
        }
    }
    out
}

/// Alphanumeric tokens of [`normalize`].
pub fn tokens(text: &str) -> Vec<String> {
    normalize(text)
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// Content words: tokens that are not stopwords and longer than one letter.
pub fn extract_keywords(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for token in tokens(text) {
        if token.len() <= 1 || is_stopword(&token) {
            continue;
        }
        if !out.iter().any(|kept| kept == &token) {
            out.push(token);
        }
    }
    out
}

/// Join keywords into one topic string.
pub fn topic_from_keywords(keywords: &[String]) -> Option<String> {
    if keywords.is_empty() {
        None
    } else {
        Some(keywords.join(" "))
    }
}

/// Stopwords used only for topic keywords. Classification never depends on
/// this list: `"who are you"` and `"how are you"` both reduce to `you` here,
/// which is the collision the phrase table exists to avoid.
pub fn is_stopword(term: &str) -> bool {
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
            | "why"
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
            | "i"
            | "me"
            | "my"
            | "mine"
            | "you"
            | "your"
            | "yours"
            | "we"
            | "us"
            | "our"
            | "ours"
            | "they"
            | "them"
            | "their"
            | "he"
            | "she"
            | "him"
            | "her"
            | "his"
            | "tell"
            | "please"
            | "really"
            | "else"
            | "also"
            | "there"
            | "here"
            | "hello"
            | "hi"
            | "hey"
            | "thanks"
            | "thank"
            | "bye"
            | "goodbye"
    )
}

/// Leftover tokens after the HORBM-style drop of `who` / `how` / `are`.
/// Used by tests to show the `"who are you"` / `"how are you"` collision.
#[cfg(test)]
pub fn stopword_cover_tokens(text: &str) -> Vec<String> {
    tokens(text)
        .into_iter()
        .filter(|token| !matches!(token.as_str(), "who" | "how" | "are" | "is" | "a" | "the"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_keep_photosynthesis() {
        assert_eq!(
            extract_keywords("What is photosynthesis?"),
            vec!["photosynthesis".to_string()]
        );
    }

    #[test]
    fn who_and_how_are_you_share_cover_tokens() {
        assert_eq!(
            stopword_cover_tokens("who are you"),
            stopword_cover_tokens("how are you")
        );
        assert_eq!(
            stopword_cover_tokens("who are you"),
            vec!["you".to_string()]
        );
    }
}
