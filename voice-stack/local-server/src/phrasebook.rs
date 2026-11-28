// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Galion lines, spoken before knowledge cards.
//!
//! The file is [`PHRASEBOOK`], owner-editable, one heard line and a tab
//! and the reply. Match uses [`horbm_prefix::normalize`]: lowercase,
//! punctuation turned into spaces. No weights. The lines are original.
//!
//! An exact key wins. A who/what-are-you question with a spare hello or
//! "anyway" still uses that identity line. The reply is the line already
//! in the book, which is a line `GALION-ONE.md` allows. Nothing is invented.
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

    /// The line for `heard`. Exact key first. A who/what-are-you shape
    /// uses the identity line already in the book. `None` when nothing fits.
    pub fn lookup(&self, heard: &str) -> Option<PhraseHit> {
        let key = horbm_prefix::normalize(heard);
        if key.is_empty() {
            return None;
        }
        if let Some(hit) = self.exact(&key) {
            return Some(hit);
        }
        let loose = loosen(&key);
        if loose != key {
            if let Some(hit) = self.exact(&loose) {
                return Some(hit);
            }
        }
        let core = if loose.is_empty() {
            key.as_str()
        } else {
            loose.as_str()
        };
        let canonical = identity_core(core)?;
        self.exact(canonical)
    }

    fn exact(&self, key: &str) -> Option<PhraseHit> {
        self.lines.iter().find(|line| line.key == key).cloned()
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }
}

/// Drop a greeting or a trailing "anyway" when a real question remains.
fn loosen(key: &str) -> String {
    let mut words: Vec<&str> = key.split(' ').filter(|word| !word.is_empty()).collect();
    while words.len() > 1 && is_lead(words[0]) {
        words.remove(0);
    }
    while words.len() > 1 && is_trail(words[words.len() - 1]) {
        words.pop();
    }
    words.join(" ")
}

fn is_lead(word: &str) -> bool {
    matches!(
        word,
        "so" | "and"
            | "but"
            | "hey"
            | "hi"
            | "hello"
            | "ok"
            | "okay"
            | "well"
            | "um"
            | "uh"
            | "oh"
            | "please"
            | "now"
            | "then"
            | "galion"
            | "tell"
            | "me"
            | "just"
            | "also"
            | "yeah"
            | "yes"
            | "can"
            | "could"
            | "would"
            | "you"
    )
}

fn is_trail(word: &str) -> bool {
    matches!(
        word,
        "please" | "galion" | "anyway" | "though" | "then" | "now" | "today" | "exactly" | "really"
    )
}

/// Shapes that are the identity question but not the exact book key.
/// The value is a key already in [`PHRASEBOOK`].
fn identity_core(core: &str) -> Option<&'static str> {
    match core {
        "who you are"
        | "who re you"
        | "who is you"
        | "who s you"
        | "who am i talking to"
        | "who am i speaking to"
        | "who is speaking"
        | "who s speaking" => Some("who are you"),
        "what re you" => Some("what are you"),
        "who s this" => Some("who is this"),
        "who s galion" => Some("who is galion"),
        "your name" => Some("what s your name"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_lines_are_exact_and_hello_is_left_to_the_card() {
        let book = Phrasebook::bundled();
        assert!(book.len() > 10);
        assert!(book.lookup("hello").is_none());
        assert!(book.lookup("Hello!").is_none());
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
        assert!(book.lookup("what is water").is_none());
        assert!(book.lookup("what is a kettle").is_none());
    }

    #[test]
    fn identity_shapes_use_the_book_line_and_do_not_invent_one() {
        let book = Phrasebook::bundled();
        let who = book.lookup("so who are you anyway").unwrap();
        assert_eq!(who.key, "who are you");
        assert_eq!(who.reply, "I'm Galion.");
        assert_eq!(who.source(), "phrase:who are you");
        assert_eq!(book.lookup("who're you").unwrap().reply, "I'm Galion.");
        assert_eq!(
            book.lookup("tell me who you are").unwrap().key,
            "who are you"
        );
        let what = book.lookup("what are you exactly").unwrap();
        assert_eq!(what.key, "what are you");
        assert_eq!(what.reply, "I'm a voice program, still learning to talk.");
        assert_eq!(
            book.lookup("what're you").unwrap().reply,
            "I'm a voice program, still learning to talk."
        );
        let name = book.lookup("your name").unwrap();
        assert_eq!(name.key, "what s your name");
        assert_eq!(name.reply, "I'm Galion.");
        let here = book.lookup("so how are you").unwrap();
        assert_eq!(here.key, "how are you");
        assert_eq!(here.reply, "I'm here.");
        assert_ne!(here.reply, "I'm Galion.");
        let slogan = book.lookup("so what are you for").unwrap();
        assert_eq!(slogan.key, "what are you for");
        assert!(slogan.reply.contains("seamless connection"));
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
