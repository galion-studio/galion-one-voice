// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Phrase-table intent router. Whole lines, not stopword leftovers.

use crate::keywords::{extract_keywords, normalize, topic_from_keywords};
use crate::session::SessionMemory;

/// Closed set of turn kinds HORBM can route.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Intent {
    Greeting,
    Identity,
    SmallTalk,
    FactualQuery,
    FollowUp,
}

impl Intent {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Greeting => "greeting",
            Self::Identity => "identity",
            Self::SmallTalk => "smalltalk",
            Self::FactualQuery => "factual",
            Self::FollowUp => "followup",
        }
    }

    /// Factual and follow-up turns go to knowledge cards.
    pub const fn routes_to_cards(self) -> bool {
        matches!(self, Self::FactualQuery | Self::FollowUp)
    }
}

/// One classified user line, with a card query when the turn needs lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClassifiedTurn {
    pub intent: Intent,
    /// Original user text, trimmed.
    pub text: String,
    /// Query for HORBM knowledge cards. Follow-ups carry the active topic.
    pub query: String,
    pub topic_keywords: Vec<String>,
    pub card_id: Option<String>,
}

/// Classify `text` against the current session. Does not mutate `session`.
pub fn classify_turn(text: &str, session: &SessionMemory) -> ClassifiedTurn {
    let trimmed = text.trim();
    let norm = normalize(trimmed);
    let intent = classify_intent(&norm);
    let topic_keywords = keywords_for(intent, trimmed, session);
    let query = query_for(intent, &norm, trimmed, session, &topic_keywords);
    let card_id = match intent {
        Intent::FollowUp => session.recent_card_id(),
        Intent::FactualQuery => None,
        _ => None,
    };
    ClassifiedTurn {
        intent,
        text: trimmed.to_string(),
        query,
        topic_keywords,
        card_id,
    }
}

fn classify_intent(norm: &str) -> Intent {
    if norm.is_empty() {
        return Intent::SmallTalk;
    }
    if is_greeting(norm) {
        return Intent::Greeting;
    }
    if is_identity(norm) {
        return Intent::Identity;
    }
    if is_follow_up(norm) {
        return Intent::FollowUp;
    }
    if is_smalltalk(norm) {
        return Intent::SmallTalk;
    }
    if is_factual(norm) {
        return Intent::FactualQuery;
    }
    if extract_keywords(norm).is_empty() {
        Intent::SmallTalk
    } else {
        Intent::FactualQuery
    }
}

fn keywords_for(intent: Intent, text: &str, session: &SessionMemory) -> Vec<String> {
    let own = extract_keywords(text);
    match intent {
        Intent::FollowUp => {
            if let Some(about) = follow_up_about(&normalize(text)) {
                extract_keywords(&about)
            } else if !own.is_empty() {
                own
            } else {
                session.recent_topic_keywords()
            }
        }
        Intent::FactualQuery => own,
        _ => own,
    }
}

fn query_for(
    intent: Intent,
    norm: &str,
    original: &str,
    session: &SessionMemory,
    topic_keywords: &[String],
) -> String {
    match intent {
        Intent::FollowUp => rewrite_follow_up(norm, session, topic_keywords),
        Intent::FactualQuery => original.trim().to_string(),
        _ => original.trim().to_string(),
    }
}

fn rewrite_follow_up(norm: &str, session: &SessionMemory, topic_keywords: &[String]) -> String {
    if let Some(about) = follow_up_about(norm) {
        return about;
    }
    let topic = topic_from_keywords(topic_keywords)
        .or_else(|| topic_from_keywords(&session.recent_topic_keywords()))
        .unwrap_or_default();
    if topic.is_empty() {
        return norm.to_string();
    }
    if is_why_follow_up(norm) {
        format!("why {topic}")
    } else {
        topic
    }
}

fn is_greeting(norm: &str) -> bool {
    matches!(
        norm,
        "hi" | "hello"
            | "hey"
            | "hiya"
            | "howdy"
            | "hi there"
            | "hello there"
            | "hey there"
            | "good morning"
            | "good afternoon"
            | "good evening"
            | "yo"
    )
}

fn is_identity(norm: &str) -> bool {
    matches!(
        norm,
        "who are you"
            | "who are you then"
            | "who is this"
            | "who is speaking"
            | "what are you"
            | "what is your name"
            | "whats your name"
            | "what s your name"
            | "tell me your name"
            | "your name"
            | "what should i call you"
            | "who am i talking to"
            | "what is your name please"
            | "whats your name please"
    ) || norm.starts_with("who are you ")
        || norm.starts_with("what is your name")
        || norm.starts_with("whats your name")
}

fn is_smalltalk(norm: &str) -> bool {
    matches!(
        norm,
        "how are you"
            | "how are you doing"
            | "how are you today"
            | "how r u"
            | "hows it going"
            | "how is it going"
            | "how have you been"
            | "whats up"
            | "what is up"
            | "whats going on"
            | "sup"
            | "thanks"
            | "thank you"
            | "thank you very much"
            | "thanks a lot"
            | "thx"
            | "bye"
            | "goodbye"
            | "good bye"
            | "see you"
            | "see ya"
            | "good night"
            | "goodnight"
            | "ok"
            | "okay"
            | "cool"
            | "nice"
            | "lol"
            | "haha"
            | "im fine"
            | "i am fine"
            | "not much"
            | "nm"
            | "you too"
            | "same to you"
            | "take care"
            | "talk soon"
    ) || norm.starts_with("how are you ")
        || norm.starts_with("thank you ")
        || norm.starts_with("thanks ")
}

fn is_follow_up(norm: &str) -> bool {
    matches!(
        norm,
        "why"
            | "why is that"
            | "why though"
            | "why so"
            | "really"
            | "is that so"
            | "is that true"
            | "tell me more"
            | "more"
            | "go on"
            | "continue"
            | "and then"
            | "keep going"
            | "what else"
            | "anything else"
            | "explain that"
            | "explain it"
            | "explain this"
            | "what do you mean"
            | "how so"
            | "and"
            | "huh"
    ) || follow_up_about(norm).is_some()
}

fn is_why_follow_up(norm: &str) -> bool {
    matches!(norm, "why" | "why is that" | "why though" | "why so")
}

fn follow_up_about(norm: &str) -> Option<String> {
    const PREFIXES: &[&str] = &[
        "and what about ",
        "what about ",
        "and how about ",
        "how about ",
    ];
    for prefix in PREFIXES {
        if let Some(rest) = norm.strip_prefix(prefix) {
            let rest = rest.trim();
            if !rest.is_empty() {
                return Some(rest.to_string());
            }
        }
    }
    None
}

fn is_factual(norm: &str) -> bool {
    const STARTS: &[&str] = &[
        "what is ",
        "whats ",
        "what are ",
        "what was ",
        "who invented ",
        "who discovered ",
        "who wrote ",
        "who made ",
        "who is ",
        "who was ",
        "why is ",
        "why are ",
        "why do ",
        "why does ",
        "why did ",
        "when did ",
        "when was ",
        "when is ",
        "where is ",
        "where are ",
        "where was ",
        "how does ",
        "how do ",
        "how did ",
        "how is ",
        "how can ",
        "explain ",
        "define ",
        "tell me about ",
        "tell me why ",
        "tell me how ",
    ];
    STARTS.iter().any(|prefix| norm.starts_with(prefix))
        || matches!(
            norm.split_whitespace().next(),
            Some("what" | "why" | "who" | "when" | "where" | "how" | "explain" | "define")
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::SessionMemory;

    fn intent_of(text: &str, session: &SessionMemory) -> Intent {
        classify_turn(text, session).intent
    }

    #[test]
    fn greetings() {
        let session = SessionMemory::new();
        for line in ["hi", "Hello", "hey!", "hello there", "good morning"] {
            assert_eq!(intent_of(line, &session), Intent::Greeting, "{line}");
        }
    }

    #[test]
    fn identity_phrases() {
        let session = SessionMemory::new();
        for line in [
            "who are you",
            "Who are you?",
            "what is your name",
            "what's your name",
            "Whats your name?",
        ] {
            assert_eq!(intent_of(line, &session), Intent::Identity, "{line}");
        }
    }

    #[test]
    fn who_are_you_does_not_collide_with_how_are_you() {
        let session = SessionMemory::new();
        let who = classify_turn("who are you", &session);
        let how = classify_turn("how are you", &session);
        assert_eq!(who.intent, Intent::Identity);
        assert_eq!(how.intent, Intent::SmallTalk);
        assert_ne!(who.intent, how.intent);
        assert_eq!(
            crate::keywords::stopword_cover_tokens("who are you"),
            crate::keywords::stopword_cover_tokens("how are you")
        );
    }

    #[test]
    fn smalltalk_phrases() {
        let session = SessionMemory::new();
        for line in [
            "how are you",
            "how's it going",
            "what's up",
            "thanks",
            "thank you",
            "bye",
            "goodbye",
        ] {
            assert_eq!(intent_of(line, &session), Intent::SmallTalk, "{line}");
        }
    }

    #[test]
    fn factual_queries_route_to_cards() {
        let session = SessionMemory::new();
        for line in [
            "what is water",
            "why is the sky blue",
            "who invented the telephone",
            "explain photosynthesis",
            "how does rain form",
        ] {
            let turn = classify_turn(line, &session);
            assert_eq!(turn.intent, Intent::FactualQuery, "{line}");
            assert!(turn.intent.routes_to_cards(), "{line}");
            assert_eq!(turn.query, line);
        }
        assert_eq!(crate::MISS_REPLY, "I don't know.");
    }

    #[test]
    fn follow_up_carries_photosynthesis() {
        let mut session = SessionMemory::new();
        session.record_turn(
            "what is photosynthesis",
            "Photosynthesis is how plants make sugar from light.",
            "card",
            Some("science.photosynthesis"),
        );
        for line in [
            "why?",
            "tell me more",
            "really?",
            "what else?",
            "explain that",
        ] {
            let turn = classify_turn(line, &session);
            assert_eq!(turn.intent, Intent::FollowUp, "{line}");
            assert!(
                turn.query.contains("photosynthesis"),
                "{line} -> {}",
                turn.query
            );
            assert_eq!(turn.card_id.as_deref(), Some("science.photosynthesis"));
        }
        let why = classify_turn("why?", &session);
        assert_eq!(why.query, "why photosynthesis");
        let more = classify_turn("tell me more", &session);
        assert_eq!(more.query, "photosynthesis");
    }

    #[test]
    fn and_what_about_uses_the_new_noun() {
        let mut session = SessionMemory::new();
        session.record_turn(
            "what is photosynthesis",
            "Plants use light.",
            "card",
            Some("p"),
        );
        let turn = classify_turn("and what about chlorophyll?", &session);
        assert_eq!(turn.intent, Intent::FollowUp);
        assert_eq!(turn.query, "chlorophyll");
        assert!(turn.topic_keywords.iter().any(|word| word == "chlorophyll"));
    }

    #[test]
    fn follow_up_looks_back_at_most_three_turns() {
        let mut session = SessionMemory::new();
        session.record_turn(
            "what is photosynthesis",
            "Plants use light.",
            "card",
            Some("p"),
        );
        session.record_turn("hello", "Hi.", "smalltalk", None);
        session.record_turn("thanks", "You're welcome.", "smalltalk", None);
        let still = classify_turn("tell me more", &session);
        assert_eq!(still.intent, Intent::FollowUp);
        assert!(still.query.contains("photosynthesis"));

        session.record_turn("bye", "Talk soon.", "smalltalk", None);
        let gone = classify_turn("tell me more", &session);
        assert_eq!(gone.intent, Intent::FollowUp);
        assert!(
            !gone.query.contains("photosynthesis"),
            "topic older than 3 turns must drop, got {}",
            gone.query
        );
    }

    #[test]
    fn why_is_the_sky_blue_is_factual_not_follow_up() {
        let mut session = SessionMemory::new();
        session.record_turn(
            "what is photosynthesis",
            "Plants use light.",
            "card",
            Some("p"),
        );
        let turn = classify_turn("why is the sky blue", &session);
        assert_eq!(turn.intent, Intent::FactualQuery);
        assert_eq!(turn.query, "why is the sky blue");
    }
}
