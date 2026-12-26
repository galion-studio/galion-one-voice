// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Token and prefix-key normalisation. Lowercase alphanumeric words.

/// Lowercase, punctuation to spaces, spaces collapsed.
pub fn phrase_key(raw: &str) -> String {
    let mut out = String::new();
    let mut space = true;
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Content tokens: alphanumeric, lowercase, length 1..=64, stopwords dropped.
pub fn index_tokens(raw: &str) -> Vec<String> {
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

fn is_stopword(token: &str) -> bool {
    matches!(
        token,
        "a" | "an"
            | "the"
            | "and"
            | "or"
            | "of"
            | "to"
            | "in"
            | "on"
            | "for"
            | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "been"
            | "it"
            | "its"
            | "this"
            | "that"
            | "with"
            | "as"
            | "at"
            | "by"
            | "from"
            | "into"
            | "than"
            | "then"
            | "so"
            | "if"
            | "but"
            | "not"
            | "no"
            | "do"
            | "does"
            | "did"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrase_key_collapses_punctuation() {
        assert_eq!(phrase_key("The kettle is on the hob."), "the kettle is on the hob");
    }

    #[test]
    fn index_tokens_drop_stopwords() {
        let tokens = index_tokens("The kettle is on the hob.");
        assert_eq!(tokens, vec!["kettle".to_string(), "hob".to_string()]);
    }
}
