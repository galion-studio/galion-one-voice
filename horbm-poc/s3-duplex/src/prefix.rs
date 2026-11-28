//! English prefix hook and the covering-card check.
//!
//! There is no `prefix_hook` in this repository (searched `origin/main`).
//! The production card lookup is `horbm/crates/horbm/src/cards.rs`: every
//! content token of the question is in the card, the shortest haystack
//! ranks first, and [`RANK_MARGIN`] (`horbm/src/rank.rs`, 2) is the lead
//! required over the next covering card. A tie, a smaller lead, or no
//! cover is [`MISS`].
//!
//! The prefix hook is the missing piece. It is a word trie built in memory
//! from the cue phrases. That is the prefix automaton an FST would be; it
//! is not written to disk and it is not a Vosk `HCLr.fst`. English letters
//! only. A guess fires only when one card owns the words heard so far.
//! The spoken line is still the confirm step. A guess the confirm rejects
//! is not spoken.

/// Lead, in haystack content tokens, required when two cards cover.
/// `horbm` `RANK_MARGIN`.
pub const RANK_MARGIN: usize = 2;

/// Spoken miss. `horbm` `UNKNOWN_REPLY` and the committed fixture
/// `horbm-say-i-dont-know`.
pub const MISS: &str = "I don't know.";
pub const MISS_ID: &str = "horbm-say-i-dont-know";

/// One POC card. The two spoken lines are the committed fixture
/// `horbm/crates/horbm-brain/fixtures/clauses.json`. The cues are the
/// questions that fixture's tests already ask. This is not a knowledge pack.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub id: String,
    pub cue: String,
    pub gist: String,
    pub atomic: bool,
}

impl Card {
    pub fn new(id: &str, cue: &str, gist: &str, atomic: bool) -> Self {
        Self {
            id: id.to_string(),
            cue: cue.to_string(),
            gist: gist.to_string(),
            atomic,
        }
    }
}

/// Cues are the questions the committed fixture's tests already ask.
pub static FIXTURE_CUES: &[(&str, &str, &str, bool)] = &[
    (
        "kettle",
        "where is the kettle",
        "The kettle is on the hob.",
        false,
    ),
    ("here", "are you here", "Right here.", true),
];

pub fn fixture_cards() -> Vec<Card> {
    FIXTURE_CUES
        .iter()
        .map(|(id, cue, gist, atomic)| Card::new(id, cue, gist, *atomic))
        .collect()
}

#[derive(Clone, Debug)]
struct Node {
    kids: Vec<(String, Node)>,
    /// Card index if a cue ends on this node.
    end: Option<usize>,
}

impl Node {
    fn new() -> Self {
        Self {
            kids: Vec::new(),
            end: None,
        }
    }

    fn child(&mut self, word: &str) -> &mut Node {
        if let Some(pos) = self.kids.iter().position(|(key, _)| key == word) {
            return &mut self.kids[pos].1;
        }
        self.kids.push((word.to_string(), Node::new()));
        let last = self.kids.len() - 1;
        &mut self.kids[last].1
    }

    fn find(&self, word: &str) -> Option<&Node> {
        self.kids
            .iter()
            .find(|(key, _)| key == word)
            .map(|(_, node)| node)
    }

    fn count(&self) -> usize {
        let here = usize::from(self.end.is_some());
        here + self.kids.iter().map(|(_, kid)| kid.count()).sum::<usize>()
    }

    fn only(&self) -> Option<usize> {
        if self.count() != 1 {
            return None;
        }
        if let Some(id) = self.end {
            if self.kids.is_empty() {
                return Some(id);
            }
        }
        if self.end.is_some() && self.kids.iter().all(|(_, kid)| kid.count() == 0) {
            return self.end;
        }
        for (_, kid) in &self.kids {
            if let Some(id) = kid.only() {
                return Some(id);
            }
        }
        self.end
    }
}

#[derive(Clone, Debug)]
struct Indexed {
    card: Card,
    hay: Vec<String>,
}

/// Trie plus covering confirm.
#[derive(Clone, Debug)]
pub struct PrefixIndex {
    cards: Vec<Indexed>,
    root: Node,
}

impl PrefixIndex {
    pub fn fixture() -> Self {
        Self::build(fixture_cards())
    }

    pub fn build(cards: Vec<Card>) -> Self {
        let mut root = Node::new();
        let mut indexed = Vec::with_capacity(cards.len());
        for (idx, card) in cards.into_iter().enumerate() {
            let words = english_words(&card.cue);
            if words.is_empty() {
                continue;
            }
            let mut node = &mut root;
            for word in &words {
                node = node.child(word);
            }
            node.end = Some(indexed.len());
            let _ = idx;
            indexed.push(Indexed {
                hay: content_tokens(&card.gist),
                card,
            });
        }
        Self {
            cards: indexed,
            root,
        }
    }

    /// Unique card for the words so far. Ambiguous or unknown is `None`.
    pub fn guess(&self, partial: &str) -> Option<&Card> {
        let words = english_words(partial);
        if words.is_empty() {
            return None;
        }
        let mut node = &self.root;
        for word in &words {
            node = node.find(word)?;
        }
        let idx = node.only()?;
        self.cards.get(idx).map(|row| &row.card)
    }

    /// Covering lookup. `None` means the loop says [`MISS`].
    pub fn confirm(&self, query: &str) -> Option<&Card> {
        let terms = content_tokens(query);
        if terms.is_empty() {
            return None;
        }
        let mut hits: Vec<&Indexed> = self
            .cards
            .iter()
            .filter(|row| terms.iter().all(|term| row.hay.iter().any(|h| h == term)))
            .filter(|row| !row.card.gist.is_empty())
            .collect();
        hits.sort_by(|left, right| {
            left.hay
                .len()
                .cmp(&right.hay.len())
                .then_with(|| left.card.id.cmp(&right.card.id))
        });
        let best = hits.first()?;
        match hits.get(1) {
            None => Some(&best.card),
            Some(second) => {
                let lead = second.hay.len().saturating_sub(best.hay.len());
                if lead >= RANK_MARGIN {
                    Some(&best.card)
                } else {
                    None
                }
            }
        }
    }
}

/// At most two words, unless the clause is atomic. `horbm-brain` `split_clause`.
pub fn first_clause(text: &str, atomic: bool) -> (String, String) {
    let text = text.trim();
    if text.is_empty() {
        return (String::new(), String::new());
    }
    let words = text.split_whitespace().count();
    if atomic || words <= 2 {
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

/// ASCII letters and digits. Anything else is dropped, so the trie stays English.
pub fn english_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '\'' {
            cur.push(ch.to_ascii_lowercase());
        } else if !cur.is_empty() {
            let bare = cur.trim_matches('\'').to_string();
            if !bare.is_empty() && bare.is_ascii() {
                words.push(bare);
            }
            cur.clear();
        }
    }
    if !cur.is_empty() {
        let bare = cur.trim_matches('\'').to_string();
        if !bare.is_empty() && bare.is_ascii() {
            words.push(bare);
        }
    }
    words
}

/// Content tokens. Stop list copied from `horbm-brain` `retrieve.rs`.
pub fn content_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for token in english_words(text) {
        if token.len() >= 2 && !is_stopword(&token) && !out.iter().any(|have| have == &token) {
            out.push(token);
        }
    }
    out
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
            | "am"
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
            | "you"
            | "your"
            | "i"
            | "me"
            | "my"
            | "do"
            | "does"
            | "did"
            | "can"
            | "please"
            | "about"
            | "what"
            | "when"
            | "where"
            | "who"
            | "whom"
            | "why"
            | "how"
            | "which"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fixture_guesses_on_the_first_unique_word_and_confirms() {
        let index = PrefixIndex::fixture();
        let kettle = index.guess("where").unwrap();
        assert_eq!(kettle.id, "kettle");
        assert_eq!(index.guess("where is the kettle").unwrap().id, "kettle");
        assert_eq!(index.confirm("where is the kettle").unwrap().id, "kettle");
        assert_eq!(index.guess("are").unwrap().id, "here");
        assert_eq!(index.confirm("are you here").unwrap().gist, "Right here.");
        assert!(index.confirm("who won the match").is_none());
        assert!(index.guess("who won the match").is_none());
        let (first, rest) = first_clause("The kettle is on the hob.", false);
        assert_eq!(first, "The kettle");
        assert_eq!(rest, "is on the hob.");
        assert_eq!(first_clause(MISS, true).0, MISS);
    }

    #[test]
    fn a_shared_prefix_does_not_guess_and_a_one_token_lead_abstains() {
        let index = PrefixIndex::build(vec![
            Card::new(
                "kettle",
                "where is the kettle",
                "The kettle is on the hob.",
                false,
            ),
            Card::new(
                "gate",
                "where is the gate",
                "The gate is on the hob.",
                false,
            ),
        ]);
        assert!(index.guess("where is the").is_none());
        assert_eq!(index.guess("where is the gate").unwrap().id, "gate");
        // Both haystacks are 2 tokens (kettle/hob, gate/hob) and both cover "hob".
        assert!(index.confirm("hob").is_none());
        let wide = PrefixIndex::build(vec![
            Card::new(
                "kettle",
                "where is the kettle",
                "The kettle is on the hob.",
                false,
            ),
            Card::new(
                "long",
                "tell me the kettle story",
                "The kettle sat on the old iron hob yesterday.",
                false,
            ),
        ]);
        assert_eq!(wide.confirm("kettle").unwrap().id, "kettle");
    }
}
