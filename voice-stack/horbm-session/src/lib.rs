// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Multi-turn session memory and intent routing for HORBM.
//!
//! [`classify_turn`] labels one user line. [`SessionMemory`] keeps the last
//! ten turns in RAM so `"tell me more"` or `"why?"` can reuse the active
//! topic. CPU only. No model, no network, no disk.

mod intent;
mod keywords;
mod session;

pub use intent::{classify_turn, ClassifiedTurn, Intent};
pub use keywords::{extract_keywords, normalize, MISS_REPLY};
pub use session::{SessionMemory, Turn, FOLLOW_UP_LOOKBACK, RING_CAP};

/// A knowledge miss is always this line. Dialogue text is never a fact.
pub fn miss_reply() -> &'static str {
    MISS_REPLY
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_turn_chat_then_follow_up() {
        let mut session = SessionMemory::new();

        let hello = classify_turn("hello", &session);
        assert_eq!(hello.intent, Intent::Greeting);
        session.record_turn("hello", "Hi.", "smalltalk", None);

        let who = classify_turn("who are you", &session);
        assert_eq!(who.intent, Intent::Identity);
        session.record_turn("who are you", "I am HORBM.", "identity", None);

        let how = classify_turn("how are you", &session);
        assert_eq!(how.intent, Intent::SmallTalk);
        session.record_turn("how are you", "Ready.", "smalltalk", None);

        let fact = classify_turn("what is photosynthesis", &session);
        assert_eq!(fact.intent, Intent::FactualQuery);
        assert!(fact.intent.routes_to_cards());
        session.record_turn(
            "what is photosynthesis",
            "Photosynthesis is how plants make sugar from light.",
            "card",
            Some("science.photosynthesis"),
        );
        assert_eq!(session.active_topic(), Some("photosynthesis"));
        assert_eq!(session.active_card_id(), Some("science.photosynthesis"));

        let more = classify_turn("tell me more", &session);
        assert_eq!(more.intent, Intent::FollowUp);
        assert_eq!(more.query, "photosynthesis");
        session.record_turn(
            "tell me more",
            "Plants take in carbon dioxide and water.",
            "card",
            Some("science.photosynthesis"),
        );

        let why = classify_turn("why?", &session);
        assert_eq!(why.intent, Intent::FollowUp);
        assert_eq!(why.query, "why photosynthesis");

        session.reset();
        let after = classify_turn("tell me more", &session);
        assert_eq!(after.intent, Intent::FollowUp);
        assert_eq!(after.query, "tell me more");
        assert!(session.is_empty());
    }

    #[test]
    fn miss_line_is_locked() {
        assert_eq!(miss_reply(), "I don't know.");
        assert_eq!(MISS_REPLY, "I don't know.");
    }
}
