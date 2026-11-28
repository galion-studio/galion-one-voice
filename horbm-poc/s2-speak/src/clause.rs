// SPDX-License-Identifier: MIT
//! First spoken piece, then the remainder.
//!
//! Same cut as `horbm_brain::split_clause` in `horbm/crates/horbm-brain/src/pick.rs`
//! with `atomic = false`: at most two words, then the rest. `TurnOut.first_clause`
//! is that piece. The mouth speaks it before the rest of the line.
//!
//! `galion-cascade` `EarlyReply` closes on `.!?` or at 16 words. This speaker does
//! not wait for that. Two words are already a clause the brain will hand to the mouth.

/// First spoken piece, then the remainder. Empty input stays empty.
pub fn split_clause(text: &str) -> (String, String) {
    let text = text.trim();
    if text.is_empty() {
        return (String::new(), String::new());
    }
    if text.split_whitespace().count() <= 2 {
        return (text.to_string(), String::new());
    }
    let mut index = 0usize;
    let mut rest_at = None;
    for (seen, word) in text.split_whitespace().enumerate() {
        let pos = text[index..]
            .find(word)
            .map(|off| index + off)
            .unwrap_or(index);
        if seen == 2 {
            rest_at = Some(pos);
            break;
        }
        index = pos + word.len();
    }
    match rest_at {
        Some(at) => (text[..at].trim_end().to_string(), text[at..].to_string()),
        None => (text.to_string(), String::new()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_words_then_the_rest() {
        assert_eq!(
            split_clause("The kettle is on the hob."),
            ("The kettle".into(), "is on the hob.".into())
        );
    }

    #[test]
    fn a_short_line_is_one_piece() {
        assert_eq!(split_clause("The kettle"), ("The kettle".into(), String::new()));
        assert_eq!(split_clause("Hi"), ("Hi".into(), String::new()));
        assert_eq!(split_clause("   "), (String::new(), String::new()));
    }
}
