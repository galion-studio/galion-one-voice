// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Dialogue-graph ranker for HORBM.
//!
//! A store (FST, card list, or any other candidate source) hands this crate
//! a slice of reply strings. [`select_reply`] scores each one against the
//! live user line and the last [`HISTORY_TURNS`] turns, then returns the
//! winner. The ranker is deterministic, CPU only, and has no model, no
//! network, and no file I/O.
//!
//! Scoring has three parts:
//!
//! 1. Lexical and topic continuity with the user's current turn and the
//!    previous two stored turns.
//! 2. Novelty: a penalty when the candidate repeats a recent bot turn.
//! 3. Conversational pacing: dead-end one-word replies and walls of text
//!    lose; a mid-length line with an open follow-up hook wins.
//!
//! The crate does not invent a reply. An empty candidate list returns
//! `None`. Dataset text is not part of this crate.

#![forbid(unsafe_code)]

mod rank;
mod state;
mod text;

pub use rank::{
    rank_candidates, score_candidate, Ranked, Score, W_CONTINUITY, W_NOVELTY, W_PACING,
};
pub use state::{DialogueState, Speaker, Turn, HISTORY_TURNS, PREV_TURNS};

/// The chosen reply. `index` is the slot in the caller's candidate slice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub index: usize,
    pub text: String,
    pub score: Score,
}

/// Pick one candidate, then record the user line and the chosen reply.
///
/// `input` is the user's current turn. `candidates` are reply strings from
/// the dialogue store. Empty strings are skipped. When every candidate is
/// empty, the user line is still stored and the result is `None`.
///
/// Ranking uses history as it stood before this call. The user line is
/// not written into the ring until after the pick, so the live turn is
/// scored as `input`, not as a previous turn.
pub fn select_reply(input: &str, candidates: &[&str], state: &mut DialogueState) -> Option<Reply> {
    let ranked = rank_candidates(input, candidates, state);
    state.push_user(input);
    let best = ranked.into_iter().next()?;
    state.push_bot(&best.text);
    Some(Reply {
        index: best.index,
        text: best.text,
        score: best.score,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_candidates_store_the_user_line_and_return_none() {
        let mut state = DialogueState::new();
        let picked = select_reply("the kettle is boiling", &[], &mut state);
        assert!(picked.is_none());
        assert_eq!(state.len(), 1);
        assert_eq!(state.turns()[0].speaker, Speaker::User);
        assert_eq!(state.turns()[0].text, "the kettle is boiling");
    }

    #[test]
    fn blank_candidates_are_skipped() {
        let mut state = DialogueState::new();
        let picked = select_reply(
            "where is the kettle",
            &["", "   ", "The kettle is on the hob. Want tea?"],
            &mut state,
        )
        .expect("one real candidate");
        assert_eq!(picked.index, 2);
        assert_eq!(picked.text, "The kettle is on the hob. Want tea?");
    }
}
