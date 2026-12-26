// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Deterministic HORBM clause composer.
//!
//! A matched card supplies a title, a summary, bullet facts, and a source
//! domain. [`compose`] turns those fields and a [`Mode`] into a short
//! spoken reply. Markdown, URLs, and citation brackets leave the spoken
//! string and return on [`Provenance`] for a collapsed Show more panel.
//!
//! [`Mode::FollowUpMore`] speaks the next unsaid fact from the same card.
//! An empty card, or a follow-up with nothing left, is [`UNKNOWN_REPLY`].
//!
//! Same input, same output. CPU only. No model, no network, no card file,
//! no `unsafe`.

#![forbid(unsafe_code)]

mod card;
mod clean;
mod compose;
mod sentence;

pub use card::MatchedCard;
pub use compose::{
    compose, compose_from, Composed, Mode, Provenance, JARVIS_CHAR_CAP, SPOKEN_CHAR_CAP,
    UNKNOWN_REPLY,
};

#[cfg(test)]
mod tests {
    use super::*;

    fn kettle() -> MatchedCard {
        MatchedCard::new(
            "Kettle",
            "The kettle is on the hob.",
            ["The hob is in the kitchen.", "The kettle is steel."],
            "fixture.local",
        )
    }

    #[test]
    fn concise_speaks_the_summary_in_one_or_two_sentences() {
        let out = compose(&kettle(), Mode::Concise);
        assert_eq!(out.spoken, "The kettle is on the hob.");
        assert_eq!(out.spoken_clauses, 1);
        assert!(!out.exhausted);
        assert!(!out.spoken.contains('{'));
        assert_eq!(out.provenance.source_domain, "fixture.local");
        assert_eq!(out.provenance.title, "Kettle");
    }

    #[test]
    fn jarvis_brief_keeps_one_sentence() {
        let card = MatchedCard::new(
            "Kettle",
            "The kettle is on the hob. The hob is warm.",
            ["The kettle is steel."],
            "fixture.local",
        );
        let brief = compose(&card, Mode::JarvisBrief);
        let concise = compose(&card, Mode::Concise);
        assert_eq!(brief.spoken, "The kettle is on the hob.");
        assert_eq!(concise.spoken, "The kettle is on the hob. The hob is warm.");
        assert!(brief.spoken.chars().count() <= JARVIS_CHAR_CAP);
    }

    #[test]
    fn follow_up_advances_and_does_not_repeat_the_lead() {
        let card = kettle();
        let first = compose(&card, Mode::Concise);
        let second = compose_from(&card, Mode::FollowUpMore, first.spoken_clauses);
        let third = compose_from(&card, Mode::FollowUpMore, second.spoken_clauses);
        let fourth = compose_from(&card, Mode::FollowUpMore, third.spoken_clauses);

        assert_eq!(first.spoken, "The kettle is on the hob.");
        assert_eq!(second.spoken, "The hob is in the kitchen.");
        assert_eq!(third.spoken, "The kettle is steel.");
        assert_ne!(second.spoken, first.spoken);
        assert_eq!(fourth.spoken, UNKNOWN_REPLY);
        assert!(fourth.exhausted);
    }

    #[test]
    fn follow_up_on_a_fresh_card_skips_the_lead() {
        let out = compose(&kettle(), Mode::FollowUpMore);
        assert_eq!(out.spoken, "The hob is in the kitchen.");
    }

    #[test]
    fn empty_card_is_the_honest_unknown() {
        let out = compose(&MatchedCard::default(), Mode::Concise);
        assert_eq!(out.spoken, UNKNOWN_REPLY);
        assert!(out.exhausted);
        assert!(out.provenance.urls.is_empty());
    }

    #[test]
    fn markdown_urls_and_citations_leave_speech_and_stay_on_provenance() {
        let card = MatchedCard::new(
            "Kettle",
            "The **kettle** is on the hob [1]. See https://example.invalid/kettle",
            ["Read [the note](https://example.invalid/note)."],
            "example.invalid",
        );
        let out = compose(&card, Mode::Concise);
        assert_eq!(out.spoken, "The kettle is on the hob.");
        assert!(!out.spoken.contains("http"));
        assert!(!out.spoken.contains("[1]"));
        assert!(!out.spoken.contains("**"));
        assert_eq!(
            out.provenance.urls,
            vec![
                "https://example.invalid/kettle".to_string(),
                "https://example.invalid/note".to_string(),
            ]
        );
        assert_eq!(out.provenance.citations, vec!["[1]".to_string()]);
        assert_eq!(out.provenance.source_domain, "example.invalid");
    }

    #[test]
    fn json_summary_is_not_spoken() {
        let card = MatchedCard::new(
            "Kettle",
            "{\"title\":\"Kettle\",\"mag\":1.2}",
            ["The kettle is on the hob."],
            "fixture.local",
        );
        let out = compose(&card, Mode::Concise);
        assert_eq!(out.spoken, "The kettle is on the hob.");
        assert!(!out.spoken.contains('{'));
    }

    #[test]
    fn long_wall_is_capped_to_two_sentences() {
        let card = MatchedCard::new(
            "Sample event",
            "The first stored sentence is short. The second stored sentence is also short. The third stored sentence waits for follow-up. Extra catalog columns wait as well.",
            ["A later fact stays for follow-up."],
            "fixture.local",
        );
        let out = compose(&card, Mode::Concise);
        assert_eq!(
            out.spoken,
            "The first stored sentence is short. The second stored sentence is also short."
        );
        assert!(!out.spoken.contains("third"));
        assert_eq!(out.spoken_clauses, 2);
        let more = compose_from(&card, Mode::FollowUpMore, out.spoken_clauses);
        assert_eq!(more.spoken, "The third stored sentence waits for follow-up.");
        let after = compose_from(&card, Mode::FollowUpMore, more.spoken_clauses);
        assert_eq!(after.spoken, "Extra catalog columns wait as well.");
        let fact = compose_from(&card, Mode::FollowUpMore, after.spoken_clauses);
        assert_eq!(fact.spoken, "A later fact stays for follow-up.");
    }

    #[test]
    fn title_is_used_only_when_summary_and_facts_are_empty() {
        let card = MatchedCard::new("Kettle", "", Vec::<String>::new(), "fixture.local");
        let out = compose(&card, Mode::Concise);
        assert_eq!(out.spoken, "Kettle.");
    }

    #[test]
    fn same_input_same_output() {
        let card = kettle();
        let a = compose(&card, Mode::Concise);
        let b = compose(&card, Mode::Concise);
        assert_eq!(a, b);
    }

    #[test]
    fn duplicate_fact_already_in_the_summary_is_skipped() {
        let card = MatchedCard::new(
            "Kettle",
            "The kettle is on the hob.",
            ["The kettle is on the hob.", "The kettle is steel."],
            "fixture.local",
        );
        let first = compose(&card, Mode::Concise);
        let more = compose_from(&card, Mode::FollowUpMore, first.spoken_clauses);
        assert_eq!(more.spoken, "The kettle is steel.");
    }
}
