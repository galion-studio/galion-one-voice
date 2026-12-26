// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Query and phrase normalisation.
//!
//! Lowercase, punctuation to spaces, contractions expanded, spaces collapsed.
//! The query path writes into a caller buffer and does not allocate.

use crate::IndexError;

/// Longest normalised query or phrase this crate accepts.
pub const NORM_CAP: usize = 1024;

/// Longest token kept. Longer tokens are dropped, matching the card loader.
pub const MAX_TOKEN_BYTES: usize = 64;

/// Question words kept after stopword filtering.
pub const QUESTION_WORDS: [&str; 6] = ["who", "what", "how", "why", "where", "when"];

/// Write the normalised form of `raw` into `out`. Returns the UTF-8 slice used.
pub fn normalize_into<'a>(raw: &str, out: &'a mut [u8]) -> Result<&'a str, IndexError> {
    let mut tmp = [0u8; NORM_CAP];
    let folded = fold_into(raw, &mut tmp)?;
    expand_into(folded, out)
}

/// True when `term` is dropped from the inverted index.
///
/// Question words stay. A query that is only stopwords still hits through
/// the exact-phrase table.
pub fn is_stopword(term: &str) -> bool {
    if is_question_word(term) {
        return false;
    }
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
            | "whom"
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
            | "we"
            | "our"
            | "you"
            | "your"
            | "he"
            | "she"
            | "they"
            | "them"
            | "their"
            | "am"
    )
}

pub fn is_question_word(term: &str) -> bool {
    matches!(term, "who" | "what" | "how" | "why" | "where" | "when")
}

/// Split a normalised string into tokens. Empty input yields no tokens.
pub fn for_each_token<'a>(norm: &'a str, mut f: impl FnMut(&'a str)) {
    if norm.is_empty() {
        return;
    }
    for token in norm.split(' ') {
        if !token.is_empty() && token.len() <= MAX_TOKEN_BYTES {
            f(token);
        }
    }
}

fn fold_into<'a>(raw: &str, out: &'a mut [u8]) -> Result<&'a str, IndexError> {
    let mut len = 0usize;
    let mut space = true;
    for ch in raw.chars() {
        if is_apostrophe(ch) {
            push_byte(out, &mut len, b'\'')?;
            space = false;
            continue;
        }
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                push_char(out, &mut len, lower)?;
            }
            space = false;
        } else if !space {
            push_byte(out, &mut len, b' ')?;
            space = true;
        }
    }
    if len > 0 && out[len - 1] == b' ' {
        len -= 1;
    }
    core::str::from_utf8(&out[..len]).map_err(|_| IndexError::BadUtf8)
}

fn expand_into<'a>(folded: &str, out: &'a mut [u8]) -> Result<&'a str, IndexError> {
    let mut len = 0usize;
    let mut first = true;
    for token in folded.split(' ') {
        if token.is_empty() {
            continue;
        }
        write_expanded_token(token, out, &mut len, &mut first)?;
    }
    core::str::from_utf8(&out[..len]).map_err(|_| IndexError::BadUtf8)
}

fn write_expanded_token(
    token: &str,
    out: &mut [u8],
    len: &mut usize,
    first: &mut bool,
) -> Result<(), IndexError> {
    if let Some((a, b)) = lookup_contraction(token) {
        write_piece(a, out, len, first)?;
        write_piece(b, out, len, first)?;
        return Ok(());
    }
    if let Some(stem) = token.strip_suffix("n't") {
        let head = n_t_head(stem).unwrap_or(stem);
        if !head.is_empty() {
            write_piece(head, out, len, first)?;
            write_piece("not", out, len, first)?;
            return Ok(());
        }
    }
    if let Some((stem, tail)) = split_clitic(token) {
        if !stem.is_empty() {
            write_piece(stem, out, len, first)?;
        }
        if !tail.is_empty() {
            write_piece(tail, out, len, first)?;
        }
        return Ok(());
    }
    write_piece(token, out, len, first)
}

fn write_piece(
    piece: &str,
    out: &mut [u8],
    len: &mut usize,
    first: &mut bool,
) -> Result<(), IndexError> {
    if piece.is_empty() {
        return Ok(());
    }
    if !*first {
        push_byte(out, len, b' ')?;
    }
    *first = false;
    push_str(out, len, piece)
}

fn lookup_contraction(token: &str) -> Option<(&'static str, &'static str)> {
    Some(match token {
        "what's" | "whats" => ("what", "is"),
        "where's" | "wheres" => ("where", "is"),
        "who's" | "whos" => ("who", "is"),
        "how's" | "hows" => ("how", "is"),
        "when's" | "whens" => ("when", "is"),
        "why's" | "whys" => ("why", "is"),
        "that's" | "thats" => ("that", "is"),
        "there's" | "theres" => ("there", "is"),
        "here's" | "heres" => ("here", "is"),
        "it's" => ("it", "is"),
        "he's" => ("he", "is"),
        "she's" => ("she", "is"),
        "i'm" => ("i", "am"),
        "you're" | "youre" => ("you", "are"),
        "they're" | "theyre" => ("they", "are"),
        "we're" => ("we", "are"),
        "i've" => ("i", "have"),
        "you've" | "youve" => ("you", "have"),
        "we've" => ("we", "have"),
        "they've" | "theyve" => ("they", "have"),
        "i'll" => ("i", "will"),
        "you'll" | "youll" => ("you", "will"),
        "he'll" => ("he", "will"),
        "she'll" => ("she", "will"),
        "we'll" => ("we", "will"),
        "they'll" | "theyll" => ("they", "will"),
        "i'd" => ("i", "would"),
        "you'd" | "youd" => ("you", "would"),
        "he'd" => ("he", "would"),
        "she'd" => ("she", "would"),
        "we'd" => ("we", "would"),
        "they'd" | "theyd" => ("they", "would"),
        "don't" | "dont" => ("do", "not"),
        "can't" | "cant" => ("can", "not"),
        "won't" | "wont" => ("will", "not"),
        "isn't" | "isnt" => ("is", "not"),
        "aren't" | "arent" => ("are", "not"),
        "wasn't" | "wasnt" => ("was", "not"),
        "weren't" | "werent" => ("were", "not"),
        "hasn't" | "hasnt" => ("has", "not"),
        "haven't" | "havent" => ("have", "not"),
        "hadn't" | "hadnt" => ("had", "not"),
        "doesn't" | "doesnt" => ("does", "not"),
        "didn't" | "didnt" => ("did", "not"),
        "couldn't" | "couldnt" => ("could", "not"),
        "shouldn't" | "shouldnt" => ("should", "not"),
        "wouldn't" | "wouldnt" => ("would", "not"),
        "mustn't" | "mustnt" => ("must", "not"),
        "let's" => ("let", "us"),
        "cannot" => ("can", "not"),
        _ => return None,
    })
}

fn n_t_head(stem: &str) -> Option<&'static str> {
    Some(match stem {
        "do" => "do",
        "does" => "does",
        "did" => "did",
        "is" => "is",
        "are" => "are",
        "was" => "was",
        "were" => "were",
        "has" => "has",
        "have" => "have",
        "had" => "had",
        "can" => "can",
        "could" => "could",
        "should" => "should",
        "would" => "would",
        "must" => "must",
        "will" => "will",
        "wo" => "will",
        "sha" => "shall",
        "need" => "need",
        _ => return None,
    })
}

fn split_clitic(token: &str) -> Option<(&str, &'static str)> {
    if let Some(stem) = token.strip_suffix("'re") {
        return Some((stem, "are"));
    }
    if let Some(stem) = token.strip_suffix("'ve") {
        return Some((stem, "have"));
    }
    if let Some(stem) = token.strip_suffix("'ll") {
        return Some((stem, "will"));
    }
    if let Some(stem) = token.strip_suffix("'d") {
        return Some((stem, "would"));
    }
    if let Some(stem) = token.strip_suffix("'m") {
        return Some((stem, "am"));
    }
    if let Some(stem) = token.strip_suffix("'s") {
        if stem.is_empty() {
            return None;
        }
        if matches!(
            stem,
            "what"
                | "where"
                | "who"
                | "how"
                | "when"
                | "why"
                | "that"
                | "there"
                | "here"
                | "it"
                | "he"
                | "she"
        ) {
            return Some((stem, "is"));
        }
        // Possessive: keep the stem, drop 's.
        return Some((stem, ""));
    }
    None
}

fn is_apostrophe(ch: char) -> bool {
    matches!(ch, '\'' | '\u{2019}' | '\u{2018}' | '\u{02BC}')
}

fn push_byte(out: &mut [u8], len: &mut usize, byte: u8) -> Result<(), IndexError> {
    if *len >= out.len() {
        return Err(IndexError::QueryTooLong);
    }
    out[*len] = byte;
    *len += 1;
    Ok(())
}

fn push_char(out: &mut [u8], len: &mut usize, ch: char) -> Result<(), IndexError> {
    let mut buf = [0u8; 4];
    let encoded = ch.encode_utf8(&mut buf);
    push_str(out, len, encoded)
}

fn push_str(out: &mut [u8], len: &mut usize, text: &str) -> Result<(), IndexError> {
    let bytes = text.as_bytes();
    let end = len
        .checked_add(bytes.len())
        .ok_or(IndexError::QueryTooLong)?;
    if end > out.len() {
        return Err(IndexError::QueryTooLong);
    }
    out[*len..end].copy_from_slice(bytes);
    *len = end;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn norm(raw: &str) -> String {
        let mut buf = [0u8; NORM_CAP];
        normalize_into(raw, &mut buf).unwrap().to_string()
    }

    #[test]
    fn lowers_and_trims_punctuation() {
        assert_eq!(norm("  Hello,  WORLD. "), "hello world");
        assert_eq!(norm("Room 12B"), "room 12b");
        assert_eq!(norm(""), "");
    }

    #[test]
    fn expands_question_contractions() {
        assert_eq!(norm("What's the kettle?"), "what is the kettle");
        assert_eq!(norm("Where's the kettle?!"), "where is the kettle");
        assert_eq!(norm("who's there"), "who is there");
        assert_eq!(norm("don't stop"), "do not stop");
        assert_eq!(norm("I'm here"), "i am here");
        assert_eq!(norm("were they ready"), "were they ready");
    }

    #[test]
    fn question_words_are_not_stopwords() {
        for word in QUESTION_WORDS {
            assert!(!is_stopword(word), "{word}");
            assert!(is_question_word(word), "{word}");
        }
        assert!(is_stopword("the"));
        assert!(is_stopword("is"));
        assert!(!is_stopword("kettle"));
    }
}
