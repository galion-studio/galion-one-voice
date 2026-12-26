// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Deterministic truth and provenance gate.
//!
//! [`TruthGate::evaluate`] reads ranked candidates already in hand. It does
//! not retrieve, does not open a file, and does not call a model. A factual
//! hit is spoken only when it is sourced, is not Wikipedia or Wikidata, is
//! not a production `fixture:*` source, meets [`MIN_SCORE`], and leads the
//! runner-up by [`MIN_MARGIN`]. Anything else is [`UNKNOWN_REPLY`].
//!
//! Ranker decision #41: speak only when the best card clearly beats the next.

#![forbid(unsafe_code)]

/// Spoken miss. Same sentence as `LOCKS.toml` `[horbm] miss`.
pub const UNKNOWN_REPLY: &str = "I don't know.";

/// Floor the top-1 score must meet. Higher score wins.
pub const MIN_SCORE: f32 = 0.50;

/// Minimum lead of top-1 over top-2. A smaller lead is a close tie.
///
/// Decision #41: speak only when the best card clearly beats the next.
pub const MIN_MARGIN: f32 = 0.10;

/// Status string that marks a card as not yet sourced.
pub const UNSOURCED_NEEDS_REVIEW: &str = "unsourced - needs review";

/// One ranked hit the gate may speak.
#[derive(Clone, Copy, Debug)]
pub struct Candidate<'a> {
    /// Stable card or record id.
    pub record_id: &'a str,
    /// Ranker score. Higher is better.
    pub score: f32,
    /// Source labels or URLs. Empty means unsourced.
    pub sources: &'a [&'a str],
    /// Card status. [`UNSOURCED_NEEDS_REVIEW`] is a miss.
    pub status: &'a str,
    /// When false, source rules are skipped. Score and margin still apply.
    pub factual: bool,
}

impl<'a> Candidate<'a> {
    /// A factual candidate with an empty status.
    #[must_use]
    pub const fn fact(record_id: &'a str, score: f32, sources: &'a [&'a str]) -> Self {
        Self {
            record_id,
            score,
            sources,
            status: "",
            factual: true,
        }
    }
}

/// Gate verdict. A miss always speaks [`UNKNOWN_REPLY`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GateDecision<'a> {
    /// Top-1 may be spoken.
    Speak {
        record_id: &'a str,
        sources: &'a [&'a str],
        confidence: f32,
        margin: f32,
    },
    /// Honest miss. `reason` is the gate cause and is not spoken.
    DontKnow { reason: &'static str },
}

impl GateDecision<'_> {
    /// Spoken line. A miss is exactly [`UNKNOWN_REPLY`]. A speak has no
    /// gate-owned sentence; the caller already holds the card text.
    #[must_use]
    pub const fn spoken_miss(&self) -> Option<&'static str> {
        match self {
            Self::Speak { .. } => None,
            Self::DontKnow { .. } => Some(UNKNOWN_REPLY),
        }
    }

    /// `true` when the gate withheld the answer.
    #[must_use]
    pub const fn is_dont_know(&self) -> bool {
        matches!(self, Self::DontKnow { .. })
    }
}

/// Production or fixture-tolerant gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TruthGate {
    production: bool,
    min_score_bits: u32,
    min_margin_bits: u32,
}

impl TruthGate {
    /// Production gate. `fixture:*` sources cannot pass.
    #[must_use]
    pub const fn production() -> Self {
        Self {
            production: true,
            min_score_bits: MIN_SCORE.to_bits(),
            min_margin_bits: MIN_MARGIN.to_bits(),
        }
    }

    /// Same thresholds as production, but `fixture:*` sources may pass.
    /// Live turns use [`TruthGate::production`].
    #[must_use]
    pub const fn allow_fixtures() -> Self {
        Self {
            production: false,
            min_score_bits: MIN_SCORE.to_bits(),
            min_margin_bits: MIN_MARGIN.to_bits(),
        }
    }

    /// Production evaluation. Same as [`TruthGate::production`] then
    /// [`TruthGate::decide`].
    #[must_use]
    pub fn evaluate<'a>(candidates: &[Candidate<'a>]) -> GateDecision<'a> {
        Self::production().decide(candidates)
    }

    /// Run this gate on `candidates`.
    #[must_use]
    pub fn decide<'a>(&self, candidates: &[Candidate<'a>]) -> GateDecision<'a> {
        if candidates.is_empty() {
            return dont_know("no candidates");
        }

        let mut best_i: Option<usize> = None;
        let mut second_i: Option<usize> = None;
        for (i, candidate) in candidates.iter().enumerate() {
            if !score_ok(candidate.score) {
                continue;
            }
            match best_i {
                None => best_i = Some(i),
                Some(b) => {
                    if candidate.score > candidates[b].score {
                        second_i = Some(b);
                        best_i = Some(i);
                    } else if second_i
                        .map(|s| candidate.score > candidates[s].score)
                        .unwrap_or(true)
                    {
                        second_i = Some(i);
                    }
                }
            }
        }

        let Some(best_i) = best_i else {
            return dont_know("no candidates");
        };
        let best = &candidates[best_i];
        let min_score = f32::from_bits(self.min_score_bits);
        let min_margin = f32::from_bits(self.min_margin_bits);

        if best.score < min_score {
            return dont_know("below minimum score");
        }

        let margin = match second_i {
            Some(s) => {
                let lead = best.score - candidates[s].score;
                if lead < min_margin {
                    return dont_know("close tie");
                }
                lead
            }
            None => best.score,
        };

        if best.factual {
            if let Some(reason) = provenance_block(best, self.production) {
                return dont_know(reason);
            }
        }

        GateDecision::Speak {
            record_id: best.record_id,
            sources: best.sources,
            confidence: best.score,
            margin,
        }
    }
}

fn dont_know<'a>(reason: &'static str) -> GateDecision<'a> {
    GateDecision::DontKnow { reason }
}

fn score_ok(score: f32) -> bool {
    score.is_finite()
}

fn provenance_block(candidate: &Candidate<'_>, production: bool) -> Option<&'static str> {
    if status_unsourced(candidate.status) {
        return Some(UNSOURCED_NEEDS_REVIEW);
    }
    if !has_source(candidate.sources) {
        return Some("unsourced");
    }
    for source in candidate.sources {
        let source = source.trim();
        if source.is_empty() {
            continue;
        }
        if production && is_fixture(source) {
            return Some("fixture");
        }
        if let Some(reason) = banned_wiki(source) {
            return Some(reason);
        }
    }
    None
}

fn status_unsourced(status: &str) -> bool {
    eq_ignore_ascii_case(status.trim(), UNSOURCED_NEEDS_REVIEW)
}

fn has_source(sources: &[&str]) -> bool {
    sources.iter().any(|source| !source.trim().is_empty())
}

fn is_fixture(source: &str) -> bool {
    source
        .as_bytes()
        .get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"fixture:"))
}

fn banned_wiki(source: &str) -> Option<&'static str> {
    let host = host_of(source)?;
    if host_matches(host, "wikipedia.org") {
        return Some("wikipedia");
    }
    if host_matches(host, "wikidata.org") {
        return Some("wikidata");
    }
    None
}

fn host_of(source: &str) -> Option<&str> {
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return None;
    }
    let rest = match trimmed.find("://") {
        Some(i) => &trimmed[i + 3..],
        None => trimmed,
    };
    let rest = match rest.rsplit_once('@') {
        Some((_, host)) => host,
        None => rest,
    };
    let end = rest
        .find(['/', '?', '#'])
        .unwrap_or(rest.len());
    let hostport = rest[..end].trim_end_matches('.');
    if hostport.is_empty() {
        return None;
    }
    let host = if hostport.starts_with('[') {
        hostport
    } else if let Some((name, _port)) = hostport.rsplit_once(':') {
        name
    } else {
        hostport
    };
    if host.is_empty() {
        None
    } else {
        Some(host)
    }
}

fn host_matches(host: &str, suffix: &str) -> bool {
    if eq_ignore_ascii_case(host, suffix) {
        return true;
    }
    let host_bytes = host.as_bytes();
    let suffix_bytes = suffix.as_bytes();
    if host_bytes.len() <= suffix_bytes.len() {
        return false;
    }
    let split = host_bytes.len() - suffix_bytes.len();
    host_bytes[split - 1] == b'.'
        && host_bytes[split..].eq_ignore_ascii_case(suffix_bytes)
}

fn eq_ignore_ascii_case(left: &str, right: &str) -> bool {
    left.eq_ignore_ascii_case(right)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOI: &[&str] = &["https://doi.org/10.1000/kettle"];
    const WIKI: &[&str] = &["https://en.wikipedia.org/wiki/Kettle"];
    const WIKIDATA: &[&str] = &["https://www.wikidata.org/wiki/Q1"];
    const FIXTURE: &[&str] = &["fixture:kettle"];
    const NONE: &[&str] = &[];

    fn miss_is_clean(decision: GateDecision<'_>) {
        assert!(decision.is_dont_know(), "{decision:?}");
        assert_eq!(decision.spoken_miss(), Some("I don't know."));
        assert_eq!(UNKNOWN_REPLY, "I don't know.");
    }

    #[test]
    fn sourced_hit_speaks() {
        let hit = Candidate::fact("kettle", 0.91, DOI);
        match TruthGate::evaluate(&[hit]) {
            GateDecision::Speak {
                record_id,
                sources,
                confidence,
                margin,
            } => {
                assert_eq!(record_id, "kettle");
                assert_eq!(sources, DOI);
                assert_eq!(confidence, 0.91);
                assert_eq!(margin, 0.91);
            }
            other => panic!("expected Speak, got {other:?}"),
        }
    }

    #[test]
    fn sourced_hit_with_clear_lead_speaks() {
        let winner = Candidate::fact("kettle", 0.90, DOI);
        let runner = Candidate::fact("hob", 0.70, DOI);
        match TruthGate::evaluate(&[runner, winner]) {
            GateDecision::Speak {
                record_id,
                confidence,
                margin,
                ..
            } => {
                assert_eq!(record_id, "kettle");
                assert_eq!(confidence, 0.90);
                assert!((margin - 0.20).abs() < 1e-6);
            }
            other => panic!("expected Speak, got {other:?}"),
        }
    }

    #[test]
    fn unsourced_candidate_is_rejected() {
        let hit = Candidate::fact("kettle", 0.95, NONE);
        let decision = TruthGate::evaluate(&[hit]);
        miss_is_clean(decision);
        assert_eq!(decision, GateDecision::DontKnow { reason: "unsourced" });
    }

    #[test]
    fn unsourced_needs_review_is_rejected() {
        let hit = Candidate {
            record_id: "kettle",
            score: 0.95,
            sources: DOI,
            status: "unsourced - needs review",
            factual: true,
        };
        let decision = TruthGate::evaluate(&[hit]);
        miss_is_clean(decision);
        assert_eq!(
            decision,
            GateDecision::DontKnow {
                reason: UNSOURCED_NEEDS_REVIEW
            }
        );
    }

    #[test]
    fn wikipedia_url_is_rejected() {
        let hit = Candidate::fact("kettle", 0.95, WIKI);
        let decision = TruthGate::evaluate(&[hit]);
        miss_is_clean(decision);
        assert_eq!(decision, GateDecision::DontKnow { reason: "wikipedia" });
    }

    #[test]
    fn wikidata_url_is_rejected() {
        let hit = Candidate::fact("kettle", 0.95, WIKIDATA);
        let decision = TruthGate::evaluate(&[hit]);
        miss_is_clean(decision);
        assert_eq!(decision, GateDecision::DontKnow { reason: "wikidata" });
    }

    #[test]
    fn wikipedia_among_real_sources_is_rejected() {
        let mixed: &[&str] = &[
            "https://doi.org/10.1000/kettle",
            "https://en.wikipedia.org/wiki/Kettle",
        ];
        let hit = Candidate::fact("kettle", 0.95, mixed);
        let decision = TruthGate::evaluate(&[hit]);
        miss_is_clean(decision);
        assert_eq!(decision, GateDecision::DontKnow { reason: "wikipedia" });
    }

    #[test]
    fn fixture_source_is_rejected_in_production() {
        let hit = Candidate::fact("kettle", 0.95, FIXTURE);
        let decision = TruthGate::evaluate(&[hit]);
        miss_is_clean(decision);
        assert_eq!(decision, GateDecision::DontKnow { reason: "fixture" });
    }

    #[test]
    fn fixture_source_may_pass_when_fixtures_are_allowed() {
        let hit = Candidate::fact("kettle", 0.95, FIXTURE);
        match TruthGate::allow_fixtures().decide(&[hit]) {
            GateDecision::Speak { record_id, .. } => assert_eq!(record_id, "kettle"),
            other => panic!("expected Speak, got {other:?}"),
        }
    }

    #[test]
    fn close_tie_is_rejected() {
        let a = Candidate::fact("red", 0.80, DOI);
        let b = Candidate::fact("blue", 0.75, DOI);
        assert!(0.80 - 0.75 < MIN_MARGIN);
        let decision = TruthGate::evaluate(&[a, b]);
        miss_is_clean(decision);
        assert_eq!(decision, GateDecision::DontKnow { reason: "close tie" });
    }

    #[test]
    fn equal_scores_are_a_close_tie() {
        let a = Candidate::fact("red", 0.80, DOI);
        let b = Candidate::fact("blue", 0.80, DOI);
        let decision = TruthGate::evaluate(&[a, b]);
        miss_is_clean(decision);
        assert_eq!(decision, GateDecision::DontKnow { reason: "close tie" });
    }

    #[test]
    fn empty_candidates_say_i_dont_know() {
        let decision = TruthGate::evaluate(&[]);
        miss_is_clean(decision);
        assert_eq!(
            decision,
            GateDecision::DontKnow {
                reason: "no candidates"
            }
        );
    }

    #[test]
    fn below_minimum_score_says_i_dont_know() {
        let hit = Candidate::fact("kettle", 0.20, DOI);
        let decision = TruthGate::evaluate(&[hit]);
        miss_is_clean(decision);
        assert_eq!(
            decision,
            GateDecision::DontKnow {
                reason: "below minimum score"
            }
        );
    }

    #[test]
    fn wikipedia_lookalike_host_is_not_banned() {
        let sources: &[&str] = &["https://notwikipedia.org/kettle"];
        let hit = Candidate::fact("kettle", 0.91, sources);
        match TruthGate::evaluate(&[hit]) {
            GateDecision::Speak { record_id, .. } => assert_eq!(record_id, "kettle"),
            other => panic!("expected Speak, got {other:?}"),
        }
    }

    #[test]
    fn failed_top1_does_not_fall_through_to_runner_up() {
        let wiki = Candidate::fact("wiki", 0.95, WIKI);
        let sourced = Candidate::fact("doi", 0.70, DOI);
        let decision = TruthGate::evaluate(&[wiki, sourced]);
        miss_is_clean(decision);
        assert_eq!(decision, GateDecision::DontKnow { reason: "wikipedia" });
    }

    /// Wall time of one [`TruthGate::evaluate`]. The laptop owns the
    /// published number. This sample only checks the 5 ms ceiling.
    #[test]
    fn evaluate_is_well_under_five_milliseconds() {
        let a = Candidate::fact("kettle", 0.91, DOI);
        let b = Candidate::fact("hob", 0.70, DOI);
        let c = Candidate::fact("mug", 0.40, DOI);
        let candidates = [a, b, c];
        const WARMUP: usize = 64;
        const SAMPLES: usize = 200;
        for _ in 0..WARMUP {
            std::hint::black_box(TruthGate::evaluate(std::hint::black_box(&candidates)));
        }
        let mut nanos = [0u64; SAMPLES];
        for sample in &mut nanos {
            let started = std::time::Instant::now();
            let decision = TruthGate::evaluate(std::hint::black_box(&candidates));
            *sample = u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX);
            std::hint::black_box(decision);
        }
        nanos.sort_unstable();
        let max = nanos[SAMPLES - 1];
        let five_ms = 5_000_000u64;
        assert!(max < five_ms, "evaluate max {max} ns is not under 5 ms");
        match TruthGate::evaluate(&candidates) {
            GateDecision::Speak { record_id, .. } => assert_eq!(record_id, "kettle"),
            other => panic!("timed case still speaks, got {other:?}"),
        }
    }
}
