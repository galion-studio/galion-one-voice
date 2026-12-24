// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Ten-turn in-memory ring. Nothing is written to disk.

use std::collections::VecDeque;

use crate::intent::{classify_turn, Intent};
use crate::keywords::topic_from_keywords;

/// How many turns the ring keeps.
pub const RING_CAP: usize = 10;
/// Follow-ups look at this many recent turns.
pub const FOLLOW_UP_LOOKBACK: usize = 3;

/// One stored exchange.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    pub user_text: String,
    pub bot_text: String,
    pub source: String,
    pub topic_keywords: Vec<String>,
    pub card_id: Option<String>,
}

/// Short-term chat state for one conversation.
#[derive(Clone, Debug, Default)]
pub struct SessionMemory {
    turns: VecDeque<Turn>,
    recent_bot_replies: VecDeque<String>,
    active_topic: Option<String>,
    active_card_id: Option<String>,
}

impl SessionMemory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Drop every stored turn and topic.
    pub fn reset(&mut self) {
        self.turns.clear();
        self.recent_bot_replies.clear();
        self.active_topic = None;
        self.active_card_id = None;
    }

    pub fn len(&self) -> usize {
        self.turns.len()
    }

    pub fn is_empty(&self) -> bool {
        self.turns.is_empty()
    }

    pub fn turns(&self) -> impl Iterator<Item = &Turn> {
        self.turns.iter()
    }

    pub fn recent_bot_replies(&self) -> impl Iterator<Item = &str> {
        self.recent_bot_replies.iter().map(String::as_str)
    }

    pub fn reply_seen_recently(&self, reply: &str) -> bool {
        self.recent_bot_replies.iter().any(|kept| kept == reply)
    }

    pub fn active_topic(&self) -> Option<&str> {
        self.active_topic.as_deref()
    }

    pub fn active_card_id(&self) -> Option<&str> {
        self.active_card_id.as_deref()
    }

    /// Topic keywords from the newest of the last [`FOLLOW_UP_LOOKBACK`] turns
    /// that still have content words.
    pub fn recent_topic_keywords(&self) -> Vec<String> {
        self.turns
            .iter()
            .rev()
            .take(FOLLOW_UP_LOOKBACK)
            .find(|turn| !turn.topic_keywords.is_empty())
            .map(|turn| turn.topic_keywords.clone())
            .unwrap_or_default()
    }

    /// Card id from the newest of the last [`FOLLOW_UP_LOOKBACK`] turns.
    pub fn recent_card_id(&self) -> Option<String> {
        self.turns
            .iter()
            .rev()
            .take(FOLLOW_UP_LOOKBACK)
            .find_map(|turn| turn.card_id.clone())
    }

    /// Store one finished turn. Oldest turn drops when the ring is full.
    pub fn record_turn(
        &mut self,
        user_text: &str,
        bot_text: &str,
        source: &str,
        card_id: Option<&str>,
    ) {
        let classified = classify_turn(user_text, self);
        let topic_keywords = match classified.intent {
            Intent::FactualQuery | Intent::FollowUp => classified.topic_keywords,
            _ => Vec::new(),
        };
        let card_id = card_id
            .map(str::to_string)
            .or_else(|| classified.card_id.clone());
        if let Some(topic) = topic_from_keywords(&topic_keywords) {
            self.active_topic = Some(topic);
        }
        if card_id.is_some() {
            self.active_card_id = card_id.clone();
        }
        if !bot_text.is_empty() {
            if self.recent_bot_replies.len() == RING_CAP {
                self.recent_bot_replies.pop_front();
            }
            self.recent_bot_replies.push_back(bot_text.to_string());
        }
        if self.turns.len() == RING_CAP {
            self.turns.pop_front();
        }
        self.turns.push_back(Turn {
            user_text: user_text.to_string(),
            bot_text: bot_text.to_string(),
            source: source.to_string(),
            topic_keywords,
            card_id,
        });
        self.refresh_active_from_lookback();
    }

    fn refresh_active_from_lookback(&mut self) {
        self.active_topic = topic_from_keywords(&self.recent_topic_keywords());
        self.active_card_id = self.recent_card_id();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_keeps_ten_turns() {
        let mut session = SessionMemory::new();
        for i in 0..12 {
            session.record_turn(&format!("turn {i} water"), "ok", "card", Some("water"));
        }
        assert_eq!(session.len(), RING_CAP);
        let first = session.turns().next().unwrap();
        assert_eq!(first.user_text, "turn 2 water");
    }

    #[test]
    fn reset_clears_topic_and_replies() {
        let mut session = SessionMemory::new();
        session.record_turn(
            "what is photosynthesis",
            "Plants make sugar.",
            "card",
            Some("photo"),
        );
        session.reset();
        assert!(session.is_empty());
        assert_eq!(session.active_topic(), None);
        assert_eq!(session.active_card_id(), None);
        assert_eq!(session.recent_bot_replies().count(), 0);
    }

    #[test]
    fn recent_replies_detect_repeats() {
        let mut session = SessionMemory::new();
        session.record_turn("hello", "Hi there.", "smalltalk", None);
        assert!(session.reply_seen_recently("Hi there."));
        assert!(!session.reply_seen_recently("Something else."));
    }
}
