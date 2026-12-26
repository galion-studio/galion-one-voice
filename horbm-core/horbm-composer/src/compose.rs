// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Compose one spoken reply from a matched card.
//!
//! Clauses come only from the card: cleaned summary first, then unused
//! facts, then the title when nothing else is speakable. Follow-up walks
//! that list. An empty list, or a follow-up past the last clause, is
//! [`UNKNOWN_REPLY`].

use crate::card::MatchedCard;
use crate::clean::{clean_prose, unspeakable};
use crate::sentence::{cap_chars, cap_sentences, ensure_stop};

/// Spoken when the card has no speakable clause, or follow-up has nothing
/// left. Same line the HORBM miss path already uses.
pub const UNKNOWN_REPLY: &str = "I don't know.";

/// Hard cap on spoken characters after cleaning. A long wall is cut at a
/// word boundary inside this budget.
pub const SPOKEN_CHAR_CAP: usize = 280;

/// Tighter cap for [`Mode::JarvisBrief`].
pub const JARVIS_CHAR_CAP: usize = 160;

/// How the reply is shaped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// First answer: one or two sentences from the lead clause.
    Concise,
    /// Next unsaid sentence or fact from the same card. Does not repeat the lead.
    FollowUpMore,
    /// First answer, one short sentence.
    JarvisBrief,
}

/// Markers stripped from speech, kept for the collapsed Show more panel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Provenance {
    pub title: String,
    pub source_domain: String,
    pub urls: Vec<String>,
    pub citations: Vec<String>,
}

/// One composed turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Composed {
    /// Chat or spoken prose. Never raw JSON.
    pub spoken: String,
    /// Structured markers for Show more. Not mixed into `spoken`.
    pub provenance: Provenance,
    /// Clauses from this card spoken so far, including this turn.
    pub spoken_clauses: usize,
    /// True when no further [`Mode::FollowUpMore`] clause remains.
    pub exhausted: bool,
}

/// First reply for `mode`. [`Mode::FollowUpMore`] on a fresh card skips the
/// lead clause, the same as a later "tell me more".
pub fn compose(card: &MatchedCard, mode: Mode) -> Composed {
    compose_from(card, mode, 0)
}

/// Continue from `spoken_clauses` returned by the previous turn.
pub fn compose_from(card: &MatchedCard, mode: Mode, spoken_clauses: usize) -> Composed {
    let prepared = prepare(card);
    let provenance = prepared.provenance;
    let units = prepared.units;

    if units.is_empty() {
        return unknown(provenance, 0, true);
    }

    match mode {
        Mode::Concise => speak_lead(&units, prepared.summary_units, 2, SPOKEN_CHAR_CAP, provenance),
        Mode::JarvisBrief => {
            speak_lead(&units, prepared.summary_units, 1, JARVIS_CHAR_CAP, provenance)
        }
        Mode::FollowUpMore => {
            let start = if spoken_clauses == 0 {
                lead_width(prepared.summary_units, 2, units.len())
            } else {
                spoken_clauses
            };
            speak_unit(&units, start, 2, SPOKEN_CHAR_CAP, provenance)
        }
    }
}

struct Prepared {
    units: Vec<String>,
    summary_units: usize,
    provenance: Provenance,
}

fn lead_width(summary_units: usize, max_sentences: usize, unit_len: usize) -> usize {
    if unit_len == 0 {
        0
    } else if summary_units == 0 {
        1
    } else {
        summary_units.min(max_sentences).min(unit_len)
    }
}

fn speak_lead(
    units: &[String],
    summary_units: usize,
    max_sentences: usize,
    char_cap: usize,
    provenance: Provenance,
) -> Composed {
    let take = lead_width(summary_units, max_sentences, units.len());
    if take == 0 {
        return unknown(provenance, 0, true);
    }
    let joined = units[..take].join(" ");
    let spoken = speak(&joined, max_sentences as u8, char_cap);
    if spoken.is_empty() || unspeakable(&spoken) {
        return unknown(provenance, take, take >= units.len());
    }
    Composed {
        spoken,
        provenance,
        spoken_clauses: take,
        exhausted: take >= units.len(),
    }
}

fn speak_unit(
    units: &[String],
    index: usize,
    max_sentences: u8,
    char_cap: usize,
    provenance: Provenance,
) -> Composed {
    if index >= units.len() {
        return unknown(provenance, units.len(), true);
    }
    let spoken = speak(&units[index], max_sentences, char_cap);
    if spoken.is_empty() || unspeakable(&spoken) {
        return unknown(provenance, index + 1, index + 1 >= units.len());
    }
    Composed {
        spoken,
        provenance,
        spoken_clauses: index + 1,
        exhausted: index + 1 >= units.len(),
    }
}

fn prepare(card: &MatchedCard) -> Prepared {
    let mut provenance = Provenance {
        title: String::new(),
        source_domain: card.source_domain.trim().to_string(),
        urls: Vec::new(),
        citations: Vec::new(),
    };

    let title = take_clean(&card.title, &mut provenance);
    provenance.title = title.clone();
    let summary = drop_thin_sentences(&take_clean(&card.summary, &mut provenance));

    let mut facts = Vec::new();
    for fact in &card.facts {
        let cleaned = drop_thin_sentences(&take_clean(fact, &mut provenance));
        if !unspeakable(&cleaned) {
            facts.push(cleaned);
        }
    }

    let mut units = Vec::new();
    let mut summary_units = 0;
    if !unspeakable(&summary) {
        for sentence in split_sentences(&summary) {
            if !unspeakable(&sentence) {
                units.push(sentence);
                summary_units += 1;
            }
        }
    }
    if units.is_empty() {
        if let Some(first) = facts.first() {
            units.push(first.clone());
            facts.remove(0);
        } else if !unspeakable(&title) {
            units.push(title.clone());
        }
    }

    for fact in facts {
        if !already_covered(&units, &fact) {
            units.push(fact);
        }
    }

    Prepared {
        units,
        summary_units,
        provenance,
    }
}

fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let one = cap_sentences(rest, 1);
        if one.is_empty() {
            break;
        }
        out.push(one.trim().to_string());
        if one.len() >= rest.len() {
            break;
        }
        rest = rest[one.len()..].trim_start();
    }
    out
}

fn take_clean(raw: &str, provenance: &mut Provenance) -> String {
    let cleaned = clean_prose(raw);
    for url in cleaned.urls {
        if !provenance.urls.iter().any(|have| have == &url) {
            provenance.urls.push(url);
        }
    }
    for cite in cleaned.citations {
        if !provenance.citations.iter().any(|have| have == &cite) {
            provenance.citations.push(cite);
        }
    }
    cleaned.text
}

fn already_covered(clauses: &[String], fact: &str) -> bool {
    let needle = normalize(fact);
    if needle.is_empty() {
        return true;
    }
    clauses.iter().any(|clause| {
        let have = normalize(clause);
        have == needle || have.contains(&needle)
    })
}

fn normalize(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
        } else if !out.ends_with(' ') && !out.is_empty() {
            out.push(' ');
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Drop a leftover fragment that is only a URL cue (`See`) after the URL
/// itself was stripped. A real clause has at least two word tokens.
fn drop_thin_sentences(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut kept = Vec::new();
    let mut rest = text;
    loop {
        let capped = cap_sentences(rest, 1);
        if capped.is_empty() {
            break;
        }
        if word_tokens(capped) >= 2 {
            kept.push(capped.trim().to_string());
        }
        if capped.len() >= rest.len() {
            break;
        }
        rest = rest[capped.len()..].trim_start();
        if rest.is_empty() {
            break;
        }
    }
    kept.join(" ")
}

fn word_tokens(text: &str) -> usize {
    text.split_whitespace()
        .filter(|word| word.chars().any(|c| c.is_alphanumeric()))
        .count()
}

fn speak(clause: &str, max_sentences: u8, char_cap: usize) -> String {
    let sentences = cap_sentences(clause, max_sentences);
    let cut = cap_chars(sentences, char_cap);
    ensure_stop(cut)
}

fn unknown(provenance: Provenance, spoken_clauses: usize, exhausted: bool) -> Composed {
    Composed {
        spoken: UNKNOWN_REPLY.to_string(),
        provenance,
        spoken_clauses,
        exhausted,
    }
}
