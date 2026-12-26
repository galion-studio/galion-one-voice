// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Session ring. Last [`HISTORY_TURNS`] utterances, RAM only.

use crate::text::{content_tokens, normalize};

/// Turns kept for ranking. Design constant.
pub const HISTORY_TURNS: usize = 8;

/// Previous turns that still count for topic continuity, besides the live
/// user line.
pub const PREV_TURNS: usize = 2;

/// Who spoke a stored turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Speaker {
    User,
    Bot,
}

/// One stored utterance.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    pub speaker: Speaker,
    pub text: String,
}

/// Conversation memory for one session. Nothing is written to disk.
#[derive(Clone, Debug, Default)]
pub struct DialogueState {
    turns: Vec<Turn>,
}

impl DialogueState {
    pub fn new() -> Self {
        Self { turns: Vec::new() }
    }

    /// Oldest first. Length is at most [`HISTORY_TURNS`].
    pub fn turns(&self) -> &[Turn] {
        &self.turns
    }

    pub fn len(&self) -> usize {
        self.turns.len()
    }

    pub fn is_empty(&self) -> bool {
        self.turns.is_empty()
    }

    /// Drop every stored turn. Same as a new session.
    pub fn clear(&mut self) {
        self.turns.clear();
    }

    /// Record a user line. Empty text is ignored.
    pub fn push_user(&mut self, text: &str) {
        self.push(Speaker::User, text);
    }

    /// Record a bot line. Empty text is ignored.
    pub fn push_bot(&mut self, text: &str) {
        self.push(Speaker::Bot, text);
    }

    fn push(&mut self, speaker: Speaker, text: &str) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return;
        }
        self.turns.push(Turn {
            speaker,
            text: trimmed.to_string(),
        });
        if self.turns.len() > HISTORY_TURNS {
            let drop = self.turns.len() - HISTORY_TURNS;
            self.turns.drain(0..drop);
        }
    }

    /// Last [`PREV_TURNS`] stored turns, oldest of those first.
    pub fn previous_turns(&self) -> &[Turn] {
        let n = self.turns.len();
        let start = n.saturating_sub(PREV_TURNS);
        &self.turns[start..]
    }

    /// Bot lines still in the ring, oldest first.
    pub fn recent_bot_turns(&self) -> impl Iterator<Item = &Turn> {
        self.turns.iter().filter(|t| t.speaker == Speaker::Bot)
    }

    /// Content tokens of the last [`PREV_TURNS`] turns, unique, in order.
    pub fn previous_content(&self) -> Vec<String> {
        let mut out = Vec::new();
        for turn in self.previous_turns() {
            for tok in content_tokens(&turn.text) {
                if !out.iter().any(|t| t == &tok) {
                    out.push(tok);
                }
            }
        }
        out
    }

    /// Normalized bot lines still in the ring.
    pub fn recent_bot_normalized(&self) -> Vec<String> {
        self.recent_bot_turns()
            .map(|t| normalize(&t.text))
            .collect()
    }

    /// Content tokens of each recent bot line.
    pub fn recent_bot_content(&self) -> Vec<Vec<String>> {
        self.recent_bot_turns()
            .map(|t| content_tokens(&t.text))
            .collect()
    }
}
