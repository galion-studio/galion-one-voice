// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Deterministic candidate scores. Continuity, novelty, pacing. Integers
//! only, so the same lines pick the same reply on every CPU.

use crate::state::DialogueState;
use crate::text::{
    content_tokens, coverage_milli, has_hook, is_dead_end, jaccard_milli, normalize, word_count,
};

/// Continuity weight. Current user line plus the previous two turns.
pub const W_CONTINUITY: i32 = 45;
/// Novelty weight. Penalty against recent bot turns.
pub const W_NOVELTY: i32 = 30;
/// Pacing weight. Length and follow-up hooks.
pub const W_PACING: i32 = 25;

/// Sweet-spot word counts for a spoken turn.
const PACE_MIN: usize = 4;
const PACE_MAX: usize = 22;
const PACE_LONG: usize = 36;
const PACE_WALL: usize = 60;

/// Score breakdown. Each part is millipoints 0..=1000. `total` is the
/// weighted sum, 0..=100_000.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Score {
    pub continuity: i32,
    pub novelty: i32,
    pub pacing: i32,
    pub total: i32,
}

impl Score {
    pub fn zero() -> Self {
        Self {
            continuity: 0,
            novelty: 0,
            pacing: 0,
            total: 0,
        }
    }
}

/// One candidate after ranking. `index` is the position in the caller's
/// slice, including skipped empty strings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ranked {
    pub index: usize,
    pub text: String,
    pub score: Score,
}

/// Score one candidate against the live user line and the stored history.
pub fn score_candidate(input: &str, candidate: &str, state: &DialogueState) -> Score {
    let cand_text = candidate.trim();
    if cand_text.is_empty() {
        return Score::zero();
    }
    let cand = content_tokens(cand_text);
    let continuity = continuity_milli(input, &cand, state);
    let novelty = novelty_milli(cand_text, &cand, state);
    let pacing = pacing_milli(cand_text);
    let total = continuity * W_CONTINUITY + novelty * W_NOVELTY + pacing * W_PACING;
    Score {
        continuity,
        novelty,
        pacing,
        total,
    }
}

/// Rank every non-empty candidate. Highest total first. Ties break by
/// continuity, then novelty, then shorter text, then lexicographic text,
/// then original index.
pub fn rank_candidates(input: &str, candidates: &[&str], state: &DialogueState) -> Vec<Ranked> {
    let mut ranked = Vec::new();
    for (index, raw) in candidates.iter().enumerate() {
        let text = raw.trim();
        if text.is_empty() {
            continue;
        }
        ranked.push(Ranked {
            index,
            text: text.to_string(),
            score: score_candidate(input, text, state),
        });
    }
    ranked.sort_by(|a, b| {
        b.score
            .total
            .cmp(&a.score.total)
            .then(b.score.continuity.cmp(&a.score.continuity))
            .then(b.score.novelty.cmp(&a.score.novelty))
            .then(word_count(&a.text).cmp(&word_count(&b.text)))
            .then(a.text.cmp(&b.text))
            .then(a.index.cmp(&b.index))
    });
    ranked
}

fn continuity_milli(input: &str, cand: &[String], state: &DialogueState) -> i32 {
    let now = content_tokens(input);
    let now_score = coverage_milli(&now, cand);
    let prev = state.previous_content();
    if prev.is_empty() {
        return now_score;
    }
    let prev_score = coverage_milli(&prev, cand);
    // Live user line weighs twice the previous-turn topic.
    (now_score * 2 + prev_score) / 3
}

fn novelty_milli(cand_text: &str, cand: &[String], state: &DialogueState) -> i32 {
    let bots_norm = state.recent_bot_normalized();
    if bots_norm.is_empty() {
        return 1000;
    }
    let cand_norm = normalize(cand_text);
    if bots_norm.iter().any(|b| b == &cand_norm) {
        return 0;
    }
    let bots = state.recent_bot_content();
    let mut worst = 0i32;
    let n = bots.len();
    for (i, bot) in bots.iter().enumerate() {
        let jac = jaccard_milli(bot, cand);
        // Most recent bot turn counts fully. Older turns decay.
        let age_from_end = (n - 1 - i) as i32;
        let weight = match age_from_end {
            0 => 1000,
            1 => 800,
            2 => 600,
            _ => 400,
        };
        let weighted = (jac * weight) / 1000;
        if weighted > worst {
            worst = weighted;
        }
    }
    (1000 - worst).clamp(0, 1000)
}

fn pacing_milli(text: &str) -> i32 {
    let n = word_count(text);
    if n == 0 {
        return 0;
    }
    // Sweet-spot lines without a hook sit at 820 so a follow-up can still
    // raise pacing to 1000. A hook on a wall of text does not rescue it.
    let mut pace = if n == 1 {
        if is_dead_end(text) {
            120
        } else if has_hook(text) {
            400
        } else {
            280
        }
    } else if n <= 3 {
        520
    } else if n <= PACE_MAX && n >= PACE_MIN {
        820
    } else if n <= PACE_LONG {
        560
    } else if n <= PACE_WALL {
        280
    } else {
        120
    };
    if has_hook(text) {
        pace = (pace + 180).min(1000);
    }
    pace
}
