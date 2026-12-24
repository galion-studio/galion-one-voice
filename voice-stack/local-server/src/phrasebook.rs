// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Exact Galion lines, spoken before knowledge cards.
//!
//! The file is [`PHRASEBOOK`], owner-editable, one heard line and a tab
//! and the reply. Match uses [`horbm_prefix::normalize`]: lowercase,
//! punctuation turned into spaces. No weights. The lines are original.
//!
//! A hit's source is `phrase:<key>`. `<key>` is that normalised heard
//! line and is never empty. A card's source stays `card:<id>`, and `<id>`
//! is the card slug, also never empty. The prerender id is the part after
//! the prefix. `phrase:how are you` prerenders as `how are you`, the same
//! way `card:kettle` prerenders as `kettle`.

/// Bundled book. Editing `phrasebook.txt` and rebuilding changes the lines.
const PHRASEBOOK: &str = include_str!("../phrasebook.txt");

/// One spoken line. `key` is the normalised heard line. `reply` is the text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PhraseHit {
    pub key: String,
    pub reply: String,
}

impl PhraseHit {
    /// `phrase:<key>`. The key is non-empty.
    pub fn source(&self) -> String {
        format!("phrase:{}", self.key)
    }
}

/// The lines from [`PHRASEBOOK`]. First key wins. A bad line is skipped.
#[derive(Clone, Debug)]
pub struct Phrasebook {
    lines: Vec<PhraseHit>,
}

impl Phrasebook {
    pub fn bundled() -> Self {
        Self::parse(PHRASEBOOK)
    }

    pub fn parse(text: &str) -> Self {
        let mut lines = Vec::new();
        for raw in text.lines() {
            let raw = raw.trim();
            if raw.is_empty() || raw.starts_with('#') {
                continue;
            }
            let Some((heard, reply)) = raw.split_once('\t') else {
                continue;
            };
            let key = horbm_prefix::normalize(heard);
            let reply = reply.trim();
            if key.is_empty() || reply.is_empty() {
                continue;
            }
            if lines.iter().any(|line: &PhraseHit| line.key == key) {
                continue;
            }
            lines.push(PhraseHit {
                key,
                reply: reply.to_string(),
            });
        }
        Self { lines }
    }

    /// Exact key after the normaliser. `None` when this book has no line.
    pub fn lookup(&self, heard: &str) -> Option<PhraseHit> {
        let key = horbm_prefix::normalize(heard);
        if key.is_empty() {
            return None;
        }
        self.lines.iter().find(|line| line.key == key).cloned()
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_lines_are_exact_including_hello() {
        let book = Phrasebook::bundled();
        assert!(book.len() > 10);
        let hello = book.lookup("hello").unwrap();
        assert_eq!(hello.reply, "Hi. I'm here.");
        assert_eq!(book.lookup("Hello!").unwrap().reply, "Hi. I'm here.");
        let name = book.lookup("What's your name?").unwrap();
        assert_eq!(name.key, "what s your name");
        assert_eq!(name.reply, "I'm Galion.");
        assert_eq!(name.source(), "phrase:what s your name");
        assert!(!name.key.is_empty());
        let here = book.lookup("where you").unwrap();
        assert_eq!(here.reply, "I'm here.");
        assert_eq!(here.source(), "phrase:where you");
        let human = book.lookup("am I talking to a human?").unwrap();
        assert_eq!(
            human.reply,
            "I'm artificial mind by GalionLabs. Not human, a new kind of mind, first of many."
        );
        assert!(!human.reply.to_ascii_lowercase().contains("sorry"));
        assert!(!human.reply.to_ascii_lowercase().contains("i hear you"));
    }

    #[test]
    fn a_note_and_a_second_key_are_dropped() {
        let book = Phrasebook::parse(
            "# note\n\nHi there\tHi. I'm here.\nhi there\tNope.\nno tab here\n\t\n",
        );
        assert_eq!(book.len(), 1);
        assert_eq!(book.lookup("hi there").unwrap().reply, "Hi. I'm here.");
        assert!(book.lookup("no tab here").is_none());
    }
}
