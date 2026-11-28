// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Local HORBM mind. A turn is [`galion_sam_horbm::CardEngine::turn_with_ear`].
//! Typed text passes no listener point. A live mic utterance passes that
//! utterance's point. The spoken line is a Galion phrasebook hit, else a
//! card whose title or alias contains a content word, else exactly
//! `I don't know.` A card's mouth says the first sourced sentence. The full
//! card stays on [`crate::reply::TurnOut::reply`] for the UI and the turn log.
//! The conversational reply pack is not spoken. `Idle` is `remember`
//! denied: cards answer, and the clause fixture covers a card miss. A granted
//! retrieval miss is `I don't know.` until the engine speaks a loaded card.
//! That card read does not take the retrieval cell lock again. A deep miss
//! on the idle path may ask the research gateway.
//! [`HorbmMind::take_gap_for`] and [`HorbmMind::research_follow_up`] are what
//! the turn log reads after the reply. A follow-up is not spoken.
//!
//! Remember and learn are the words in [`crate::host::HostConfig`]. This
//! process does not call [`std::env::set_var`]. `grant` opens the person
//! diary at an absolute path. Any other word leaves it closed. `Brain::open`
//! in `voice-stack/pipeline-orchestrator` still returns `horbm is not linked`.
//! That is not this process. There is no knowledge-ro listener in this crate.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use galion_sam_horbm::{CardEngine, ReplyEngine as HorbmReply};

use crate::host::HostConfig;
use crate::reply::{Pad, ReplyEngine, TurnOut};

/// One idle thought. Fields are the inner turn and the lean. No prose.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct IdleInner {
    pub verb: String,
    pub lean: String,
    pub surprise: f32,
    pub learned: bool,
    pub slots: Vec<String>,
}

/// What one turn handed to `Brain::turn_with_ear`. Production leaves this unset.
pub(crate) struct EarTrace {
    last_point: Mutex<Option<(f32, f32, f32)>>,
    with_point: AtomicU32,
    without: AtomicU32,
    last_turn: Mutex<Option<TurnOut>>,
}

impl EarTrace {
    pub(crate) fn new() -> Self {
        Self {
            last_point: Mutex::new(None),
            with_point: AtomicU32::new(0),
            without: AtomicU32::new(0),
            last_turn: Mutex::new(None),
        }
    }

    fn record(&self, ear: Option<horbm::Heard>, turn: &TurnOut) {
        match ear {
            Some(point) => {
                *self
                    .last_point
                    .lock()
                    .unwrap_or_else(|err| err.into_inner()) =
                    Some((point.valence, point.arousal, point.confidence));
                self.with_point.fetch_add(1, Ordering::Relaxed);
            }
            None => {
                self.without.fetch_add(1, Ordering::Relaxed);
            }
        }
        *self.last_turn.lock().unwrap_or_else(|err| err.into_inner()) = Some(turn.clone());
    }

    pub(crate) fn last_point(&self) -> Option<(f32, f32, f32)> {
        *self
            .last_point
            .lock()
            .unwrap_or_else(|err| err.into_inner())
    }

    pub(crate) fn with_point(&self) -> u32 {
        self.with_point.load(Ordering::Relaxed)
    }

    pub(crate) fn without(&self) -> u32 {
        self.without.load(Ordering::Relaxed)
    }

    pub(crate) fn last_turn(&self) -> Option<TurnOut> {
        self.last_turn
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }
}

pub struct HorbmMind {
    engine: CardEngine,
    trace: Option<Arc<EarTrace>>,
    /// Gap queue already offered to a turn. The next take returns only a
    /// newer entry, so one miss is logged once.
    seen_gaps: Vec<horbm::Gap>,
    /// Exact Galion lines. Checked before cards. Not the reply pack.
    phrases: crate::phrasebook::Phrasebook,
}

impl HorbmMind {
    /// Scripted and unit-test opener. Remember and learn stay deny. The diary
    /// path is absolute and is not created.
    pub fn open(knowledge_dir: &Path) -> Self {
        let root = std::env::temp_dir().join(format!("galion-horbm-mind-{}", std::process::id()));
        Self::open_configured(knowledge_dir, &HostConfig::deny_under(root))
    }

    /// Live opener. `config.diary_path` is absolute. The directory is created
    /// by [`crate::host::HostSession::boot`] only when a grant needs it.
    pub fn open_configured(knowledge_dir: &Path, config: &HostConfig) -> Self {
        let cases = config.data_root.join("cases");
        Self {
            engine: CardEngine::open_with_remember(
                &config.diary_path,
                knowledge_dir,
                &cases,
                Some(config.remember.word.as_str()),
            ),
            trace: None,
            seen_gaps: Vec::new(),
            phrases: crate::phrasebook::Phrasebook::bundled(),
        }
    }

    pub(crate) fn with_trace(mut self, trace: Arc<EarTrace>) -> Self {
        self.trace = Some(trace);
        self
    }

    /// `GALION_HORBM_KNOWLEDGE` when that directory already exists. On the
    /// laptop, `G:\galion\horbm\knowledge` is next. Then `var/knowledge` when
    /// it already holds a card. Otherwise the tracked example card. Nothing
    /// is created. Grants stay deny; the live process uses [`Self::open_configured`].
    pub fn from_env() -> Self {
        Self::open(&knowledge_dir())
    }

    /// Id loaded by the brain. This host does not pass a persona name.
    pub fn persona_id(&self) -> String {
        self.engine.brain().persona().id().to_string()
    }

    pub fn person_id(&self) -> String {
        self.engine.brain().person_id().to_string()
    }

    /// [`horbm::PersonMemory::end_session`]. Refused when remember is denied.
    pub fn end_diary_session(&mut self, at: &str) -> horbm::WriteOutcome {
        let person = self.person_id();
        match self.engine.brain_mut().person_memory() {
            Some(memory) => memory.end_session(&person, at),
            None => horbm::WriteOutcome::Refused,
        }
    }

    /// One idle thought. Not called from a turn.
    ///
    /// follow-up: switch to S77's `persona_inner()` / `persona_nudge()` once they are on main.
    pub(crate) fn idle_inner(&mut self) -> Result<IdleInner, String> {
        // Token life does not step the moment. The slower goals do, once.
        let turn = self.engine.brain_mut().inner_turn(0, "", None);
        let note = self
            .engine
            .brain_mut()
            .persona_nudge("", None, false)
            .map_err(|_| "persona-nudge".to_string())?;
        let slots = slot_tokens(self.engine.brain().inner());
        Ok(IdleInner {
            verb: turn.outbound.verb_str().to_string(),
            lean: note.lean().verb.as_str().to_string(),
            surprise: turn.surprise,
            learned: turn.learned,
            slots,
        })
    }

    /// Cards the open directory contributed. One for the shipped kettle note.
    pub fn knowledge_cards(&self) -> usize {
        self.engine.cards()
    }

    pub fn knowledge_path(&self) -> &Path {
        self.engine.knowledge_dir()
    }

    /// Id for an early guess. A phrasebook key, else a card id. Read only:
    /// no turn, no mood, no diary, no log. The id is non-empty. The reply
    /// still comes from [`Self::turn_heard`].
    pub fn draft_card_id(&self, guess: &str) -> Option<String> {
        if let Some(hit) = self.phrases.lookup(guess) {
            return Some(hit.key);
        }
        self.engine.draft_card_id(guess)
    }

    /// Line for a duplex prerender. Read only. A phrasebook hit is
    /// `(key, reply)`. A card hit is `(card id, first sentence)`. Both ids
    /// are non-empty. `None` on a miss. The text is that line, never a
    /// dialogue completion. The turn log still keeps the full card.
    pub fn draft_line(&self, guess: &str) -> Option<(String, String)> {
        if let Some(hit) = self.phrases.lookup(guess) {
            return Some((hit.key, hit.reply));
        }
        let (id, gist) = self.engine.draft_line(guess)?;
        let spoken = speech_text(&gist, &[format!("card:{id}")]);
        Some((id, spoken))
    }

    /// Newest gap whose `heard` equals `heard` trimmed, at most once.
    ///
    /// The queue is [`horbm::Brain::gaps`]. A second call returns [`None`]
    /// until a later turn records another gap for that same line. This does
    /// not remove the brain's copy and it does not block.
    pub fn take_gap_for(&mut self, heard: &str) -> Option<horbm::Gap> {
        let query = heard.trim();
        if query.is_empty() {
            return None;
        }
        let current = self.engine.brain().gaps().to_vec();
        let start = fresh_gap_index(&self.seen_gaps, &current);
        let found = current[start..]
            .iter()
            .rev()
            .find(|gap| gap.heard == query)
            .cloned();
        self.seen_gaps = current;
        found
    }

    /// Research result that has finished since the last take.
    ///
    /// Pass-through to [`horbm::Brain::research_follow_up`]. It does not
    /// block, and it does not change the reply already returned.
    pub fn research_follow_up(&mut self) -> Option<horbm::ResearchFollowUp> {
        self.engine.brain_mut().research_follow_up()
    }

    /// One spoken line for every answer path.
    ///
    /// Order: an exact phrasebook line, then a confident knowledge card,
    /// then exactly `I don't know.`. The reply pack is not consulted.
    fn answer_heard(&mut self, heard: &str, ear: Option<horbm::Heard>) -> Result<TurnOut, String> {
        if let Some(hit) = self.phrases.lookup(heard) {
            return Ok(self.finish(ear, phrase_out(&hit)));
        }
        let mut out = self.from_cards(heard, ear);
        let from_card = out.sources.iter().any(|source| source.starts_with("card:"));
        if from_card && !self.engine.accepts_card(heard) {
            out = miss_keeping(out);
        }
        Ok(self.finish(ear, out))
    }

    fn from_cards(&mut self, heard: &str, ear: Option<horbm::Heard>) -> TurnOut {
        let out = self.engine.turn_with_ear(heard, ear);
        let meta = self.engine.mood_meta();
        let (first_clause, rest) = crate::mouth::clause_pair(&out.reply);
        TurnOut {
            reply: out.reply,
            intent_json: format!("\"{}\"", meta.intent),
            arm_json: "null".into(),
            propensity: out.propensity,
            evidence: out.evidence,
            sources: out.sources,
            violations: out.violations,
            lookup_us: out.lookup_us,
            took_us: out.took_us,
            mood: Pad {
                arousal: out.mood.arousal,
                valence: out.mood.valence,
                dominance: out.mood.dominance,
            },
            empathy_e: meta.e,
            prosody_rate: meta.rate,
            prosody_energy: meta.energy,
            prosody_pitch_st: meta.pitch_st,
            prosody_pause_ms: meta.pause_ms,
            first_clause,
            rest,
        }
    }

    fn finish(&self, ear: Option<horbm::Heard>, mapped: TurnOut) -> TurnOut {
        if let Some(trace) = &self.trace {
            trace.record(ear, &mapped);
        }
        mapped
    }
}

fn phrase_out(hit: &crate::phrasebook::PhraseHit) -> TurnOut {
    let (first_clause, rest) = crate::mouth::clause_pair(&hit.reply);
    let source = hit.source();
    TurnOut {
        reply: hit.reply.clone(),
        intent_json: "\"chat\"".into(),
        arm_json: "null".into(),
        propensity: 0.0,
        evidence: vec![source.clone()],
        sources: vec![source],
        violations: 0,
        lookup_us: 0,
        took_us: 0,
        mood: Pad::RESTING,
        empathy_e: 0.0,
        prosody_rate: 1.0,
        prosody_energy: 1.0,
        prosody_pitch_st: 0.0,
        prosody_pause_ms: 0.0,
        first_clause,
        rest,
    }
}

/// What the mouth says.
///
/// A knowledge card speaks its first sourced sentence. [`TurnOut::reply`]
/// stays the full card for the UI and the turn log. A phrasebook line and
/// a miss are spoken whole.
pub(crate) fn speech_text(reply: &str, sources: &[String]) -> String {
    let card = sources.iter().any(|source| source.starts_with("card:"));
    if !card {
        return reply.to_string();
    }
    let sentence = first_sourced_sentence(reply);
    if sentence.is_empty() {
        reply.to_string()
    } else {
        sentence
    }
}

/// First sentence of a sourced card. An abbreviation or a decimal does not
/// close it. No sentence mark means the whole line is that sentence.
fn first_sourced_sentence(text: &str) -> String {
    let text = text.trim();
    if text.is_empty() {
        return String::new();
    }
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut word_start = 0usize;
    for n in 0..chars.len() {
        let (idx, ch) = chars[n];
        if ch.is_whitespace() {
            word_start = idx + ch.len_utf8();
            continue;
        }
        if !matches!(ch, '.' | '!' | '?') {
            continue;
        }
        let mut after = n + 1;
        while after < chars.len() && matches!(chars[after].1, '"' | '\'' | ')' | ']' | '”' | '’')
        {
            after += 1;
        }
        let boundary = after == chars.len() || chars[after].1.is_whitespace();
        if !boundary {
            continue;
        }
        let word = text[word_start..idx].trim();
        if ch == '.' && holds_sentence(word) {
            continue;
        }
        let end = chars[after - 1].0 + chars[after - 1].1.len_utf8();
        return text[..end].trim().to_string();
    }
    text.to_string()
}

fn holds_sentence(word: &str) -> bool {
    let word = word.trim_matches(|c: char| matches!(c, '"' | '\'' | '(' | ')' | '[' | ']'));
    if word.is_empty() {
        return true;
    }
    if word.contains('.') {
        return true;
    }
    matches!(
        word.to_ascii_lowercase().as_str(),
        "mr" | "mrs" | "ms" | "dr" | "st" | "jr" | "sr" | "prof" | "vs" | "etc" | "eg" | "ie"
    )
}

fn miss_keeping(out: TurnOut) -> TurnOut {
    let reply = horbm::UNKNOWN_REPLY.to_string();
    let (first_clause, rest) = crate::mouth::clause_pair(&reply);
    TurnOut {
        reply,
        sources: vec!["honest:unknown".into()],
        evidence: Vec::new(),
        first_clause,
        rest,
        ..out
    }
}

/// Index in `current` where entries newer than `seen` begin.
///
/// The brain drops the oldest gap at the cap and may replace one in place
/// when a follow-up finishes. The longest suffix of `seen` that is a prefix
/// of `current` is the part already offered.
fn fresh_gap_index(seen: &[horbm::Gap], current: &[horbm::Gap]) -> usize {
    let max = seen.len().min(current.len());
    for kept in (0..=max).rev() {
        if seen[seen.len() - kept..] == current[..kept] {
            return kept;
        }
    }
    0
}

pub fn knowledge_dir() -> PathBuf {
    let example = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("knowledge");
    let var_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../var/knowledge");
    let windows = PathBuf::from(galion_sam_horbm::WINDOWS_KNOWLEDGE_DIR);
    select_knowledge_dir(
        std::env::var("GALION_HORBM_KNOWLEDGE").ok().as_deref(),
        &windows,
        &var_dir,
        &example,
    )
}

/// First directory that already exists, in the order the 7881 process uses.
pub fn select_knowledge_dir(
    env_value: Option<&str>,
    windows: &Path,
    var_dir: &Path,
    example: &Path,
) -> PathBuf {
    if let Some(dir) = galion_sam_horbm::knowledge_dir_from_env(env_value) {
        return dir;
    }
    if windows.is_dir() {
        return windows.to_path_buf();
    }
    if has_card(var_dir) {
        return var_dir.to_path_buf();
    }
    example.to_path_buf()
}

fn slot_tokens(inner: &horbm::InnerLife) -> Vec<String> {
    let mut out = Vec::new();
    for index in 0..8 {
        for motive in [
            inner.care(index),
            inner.want(index),
            inner.expect(index),
            inner.learned(index),
        ]
        .into_iter()
        .flatten()
        {
            let token = motive.token_str();
            if !token.is_empty() {
                out.push(token.to_string());
            }
        }
    }
    out
}

fn has_card(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        matches!(
            entry.path().extension().and_then(|s| s.to_str()),
            Some("md" | "json")
        )
    })
}

impl ReplyEngine for HorbmMind {
    fn name(&self) -> &str {
        "horbm"
    }

    fn turn(&mut self, heard: &str) -> Result<TurnOut, String> {
        self.turn_heard(heard, None)
    }

    fn turn_heard(&mut self, heard: &str, ear: Option<horbm::Heard>) -> Result<TurnOut, String> {
        // Duplex `set_answerer`, `POST /v2/say`, and half-duplex `/v1/turn`
        // all enter here.
        self.answer_heard(heard, ear)
    }

    fn tick(&mut self) -> Option<Pad> {
        let pad = self.engine.tick();
        Some(Pad {
            arousal: pad.arousal,
            valence: pad.valence,
            dominance: pad.dominance,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use galion_sam_horbm::UNKNOWN_REPLY as BRIDGE_UNKNOWN;

    #[test]
    fn draft_card_id_is_read_only_and_never_changes_the_reply() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("knowledge");
        let mut plain = HorbmMind::open(&dir);
        let mut probed = HorbmMind::open(&dir);
        assert_eq!(
            probed.draft_card_id("where is the kettle").as_deref(),
            Some("kettle")
        );
        let line = probed.draft_line("where is the kettle").unwrap();
        assert_eq!(line.0, "kettle");
        assert_eq!(line.1, "The kettle is on the stove.");
        assert_eq!(probed.draft_card_id("who won the match"), None);
        assert_eq!(probed.draft_line("who won the match"), None);
        for line in ["where is the kettle", "who won the match"] {
            let a = plain.turn(line).unwrap();
            let b = probed.turn(line).unwrap();
            assert_eq!(a.reply, b.reply);
            assert_eq!(a.sources, b.sources);
        }
        assert_eq!(
            probed.turn("who won the match").unwrap().reply,
            "I don't know."
        );
    }

    #[test]
    fn shipped_card_answers_and_a_miss_does_not_guess() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("knowledge");
        let names_before = names(&dir);
        let mut mind = HorbmMind::open(&dir);
        let hit = mind.turn("where is the kettle").unwrap();
        assert_eq!(hit.reply, "The kettle is on the stove.");
        assert_eq!(hit.first_clause, "The kettle");
        assert_eq!(hit.rest, "is on the stove.");
        assert!(hit.sources.iter().any(|s| s == "card:kettle"));
        assert!(!hit.reply.contains("brain-unlinked"));
        let miss = mind.turn("who won the match").unwrap();
        assert_eq!(miss.reply, "I don't know.");
        assert_eq!(miss.first_clause, "I don't know.");
        assert!(miss.rest.is_empty());
        assert_eq!(miss.reply, BRIDGE_UNKNOWN);
        assert_eq!(miss.sources, vec!["honest:unknown".to_string()]);
        let tired = mind.turn("I am so tired").unwrap();
        assert_eq!(tired.reply, "I don't know.");
        assert!(tired.empathy_e > 0.0);
        assert!(tired.mood.valence > 0.0);
        assert!(tired.prosody_rate.is_finite());
        assert!(!tired.reply.to_ascii_lowercase().contains("sorry"));
        assert_eq!(names(&dir), names_before);
        assert!(!dir.join("memory").exists());
        assert_eq!(mind.knowledge_cards(), 1);
        assert_eq!(mind.knowledge_path(), dir);
    }

    #[test]
    fn granted_remember_still_speaks_the_shipped_kettle_card() {
        let root = std::env::temp_dir().join(format!(
            "galion-grant-kettle-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        let mut cfg = HostConfig::deny_under(&root);
        cfg.remember.word = "grant".into();
        cfg.remember.granted = true;
        cfg.retrieval.remember = true;
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("knowledge");
        let mut mind = HorbmMind::open_configured(&dir, &cfg);
        let hit = mind.turn("where is the kettle").unwrap();
        assert_eq!(hit.reply, "The kettle is on the stove.");
        assert_eq!(hit.first_clause, "The kettle");
        assert_eq!(hit.rest, "is on the stove.");
        assert!(
            hit.sources
                .iter()
                .any(|source| source == "card:kettle" || source.starts_with("retrieve:")),
            "{:?}",
            hit.sources
        );
        let miss = mind.turn("who won the match").unwrap();
        assert_eq!(miss.reply, "I don't know.");
        drop(mind);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn text_turn_matches_a_turn_with_no_ear_point() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("knowledge");
        let mut mind = HorbmMind::open(&dir);
        let via_turn = mind.turn("where is the kettle").unwrap();
        let via_ear = mind.turn_heard("where is the kettle", None).unwrap();
        assert_eq!(via_turn.reply, via_ear.reply);
        assert_eq!(via_turn.reply, "The kettle is on the stove.");
        assert_eq!(via_turn.sources, via_ear.sources);
        assert_eq!(via_turn.evidence, via_ear.evidence);
        assert_eq!(via_turn.first_clause, via_ear.first_clause);
        assert_eq!(via_turn.rest, via_ear.rest);
        assert_eq!(via_turn.intent_json, via_ear.intent_json);
        assert_eq!(via_turn.arm_json, via_ear.arm_json);
        assert_eq!(via_turn.mood, via_ear.mood);
        assert_eq!(via_turn.violations, via_ear.violations);
        assert_eq!(via_turn.empathy_e.to_bits(), via_ear.empathy_e.to_bits());
        assert_eq!(
            via_turn.prosody_rate.to_bits(),
            via_ear.prosody_rate.to_bits()
        );
        assert_eq!(
            via_turn.prosody_energy.to_bits(),
            via_ear.prosody_energy.to_bits()
        );
        assert_eq!(
            via_turn.prosody_pitch_st.to_bits(),
            via_ear.prosody_pitch_st.to_bits()
        );
        assert_eq!(
            via_turn.prosody_pause_ms.to_bits(),
            via_ear.prosody_pause_ms.to_bits()
        );
        assert_eq!(via_turn.propensity.to_bits(), via_ear.propensity.to_bits());
    }

    #[test]
    fn knowledge_dir_falls_back_to_the_example_card() {
        let root = std::env::temp_dir().join(format!(
            "horbm-knowledge-pick-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let example = root.join("example");
        let windows = root.join("windows");
        let var_dir = root.join("var");
        std::fs::create_dir_all(&example).unwrap();
        let picked = select_knowledge_dir(None, &windows, &var_dir, &example);
        assert_eq!(picked, example);
        std::fs::create_dir_all(&windows).unwrap();
        let picked = select_knowledge_dir(
            Some("/no/such/horbm/knowledge"),
            &windows,
            &var_dir,
            &example,
        );
        assert_eq!(picked, windows);
        let env_dir = root.join("env");
        std::fs::create_dir_all(&env_dir).unwrap();
        let picked = select_knowledge_dir(
            Some(env_dir.to_str().unwrap()),
            &windows,
            &var_dir,
            &example,
        );
        assert_eq!(picked, env_dir);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn phrasebook_speaks_before_cards_and_a_miss_stays_exact() {
        let knowledge = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("knowledge");
        let mut mind = HorbmMind::open(&knowledge);
        let name = mind.turn("what's your name").unwrap();
        assert_eq!(name.reply, "I'm Galion.");
        assert_eq!(name.sources, vec!["phrase:what s your name".to_string()]);
        assert_eq!(name.answer_source(), "phrase");
        assert!(!name.reply.to_ascii_lowercase().contains("quran"));
        assert!(name.sources.iter().all(|source| !source.contains("quran")));
        assert!(name.sources.iter().all(|source| !source.is_empty()));
        let here = mind.turn("how are you").unwrap();
        assert_eq!(here.reply, "I'm here.");
        assert_eq!(here.sources, vec!["phrase:how are you".to_string()]);
        assert_eq!(here.answer_source(), "phrase");
        let mishear = mind.turn("where you").unwrap();
        assert_eq!(mishear.reply, "I'm here.");
        assert_eq!(mishear.sources, vec!["phrase:where you".to_string()]);
        let human = mind.turn("am I talking to a human").unwrap();
        assert_eq!(
            human.reply,
            "I'm artificial mind by GalionLabs. Not human, a new kind of mind, first of many."
        );
        assert!(human.sources[0].starts_with("phrase:"));
        assert!(!human.sources[0].is_empty());
        let kettle = mind.turn("where is the kettle").unwrap();
        assert_eq!(kettle.reply, "The kettle is on the stove.");
        assert_eq!(kettle.answer_source(), "card");
        assert!(kettle.sources.iter().any(|source| source == "card:kettle"));
        let titled = mind.turn("what is a kettle").unwrap();
        assert_eq!(titled.reply, "The kettle is on the stove.");
        assert!(titled.sources.iter().any(|source| source == "card:kettle"));
        let miss = mind.turn("what is the capital of nowhere").unwrap();
        assert_eq!(miss.reply, "I don't know.");
        assert_eq!(miss.answer_source(), "miss");
        assert!(miss.sources.iter().all(|source| source != "pack"));
        let draft = mind.draft_line("how are you").unwrap();
        assert_eq!(draft.0, "how are you");
        assert_eq!(draft.1, "I'm here.");
        assert!(!draft.0.is_empty());
        assert_eq!(
            mind.draft_card_id("how are you").as_deref(),
            Some("how are you")
        );
    }

    #[test]
    fn hello_stays_the_card_and_a_body_only_kettle_is_a_miss() {
        let book = crate::phrasebook::Phrasebook::bundled();
        assert!(book.lookup("hello").is_none());
        let knowledge = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("knowledge");
        let mut plain = HorbmMind::open(&knowledge);
        assert_eq!(plain.turn("hello").unwrap().reply, "I don't know.");

        let dir = std::env::temp_dir().join(format!(
            "horbm-mind-hello-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(dir.join("horbm")).unwrap();
        std::fs::write(
            dir.join("horbm").join("fixture-hello.json"),
            r#"{
  "id": "fixture-hello",
  "title": "Hi there.",
  "section": "horbm",
  "category": "fixture",
  "summary": "Hi there. How can I help?",
  "body": "Hi there. How can I help?",
  "claim_type": "fact",
  "sources": [{"title": "Galion knowledge fixture", "url": "https://github.com/galion-studio/galion-knowledge", "author": "Galion Labs", "date": "2026-11-18", "accessed": "2026-11-22"}],
  "evidence_strength": "strong",
  "said_by": "Galion Labs",
  "as_of_date": "2026-11-18",
  "status": "draft",
  "contested_views": [],
  "related": [],
  "aliases": ["hello"]
}
"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("notes.md"),
            "# Notes\nThe kettle is on the stove.\n",
        )
        .unwrap();
        let mut mind = HorbmMind::open(&dir);
        let hello = mind.turn("hello").unwrap();
        assert_eq!(hello.reply, "Hi there. How can I help?");
        assert!(hello
            .sources
            .iter()
            .any(|source| source == "card:fixture-hello"));
        assert!(hello
            .sources
            .iter()
            .all(|source| !source.starts_with("phrase:")));
        assert!(hello.sources.iter().all(|source| source != "pack"));
        let hi = mind.turn("hi").unwrap();
        assert_eq!(hi.reply, "Hi. I'm here.");
        assert_eq!(hi.sources, vec!["phrase:hi".to_string()]);
        let body = mind.turn("what is a kettle").unwrap();
        assert_eq!(body.reply, "I don't know.");
        assert_eq!(body.answer_source(), "miss");
        assert!(!body.reply.contains("stove"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn who_are_you_speaks_the_identity_line_not_the_how_are_you_card() {
        let dir = std::env::temp_dir().join(format!(
            "horbm-mind-identity-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(dir.join("horbm")).unwrap();
        std::fs::write(
            dir.join("horbm").join("fixture-how-are-you.json"),
            r#"{
  "id": "fixture-how-are-you",
  "title": "How are you",
  "section": "horbm",
  "category": "fixture",
  "summary": "I am doing well today.",
  "body": "I am doing well today.",
  "claim_type": "fact",
  "sources": [{"title": "Galion knowledge fixture", "url": "https://github.com/galion-studio/galion-knowledge", "author": "Galion Labs", "date": "2026-11-18", "accessed": "2026-11-22"}],
  "evidence_strength": "strong",
  "said_by": "Galion Labs",
  "as_of_date": "2026-11-18",
  "status": "draft",
  "contested_views": [],
  "related": [],
  "aliases": ["how are you", "you"]
}
"#,
        )
        .unwrap();
        let mut mind = HorbmMind::open(&dir);
        let who = mind.turn("who are you").unwrap();
        assert_eq!(who.reply, "I'm Galion.");
        assert_eq!(who.sources, vec!["phrase:who are you".to_string()]);
        assert_eq!(who.answer_source(), "phrase");
        assert!(!who.reply.contains("doing well"));
        let shaped = mind.turn("so who are you anyway").unwrap();
        assert_eq!(shaped.reply, "I'm Galion.");
        assert_eq!(shaped.sources, vec!["phrase:who are you".to_string()]);
        let what = mind.turn("what are you").unwrap();
        assert_eq!(what.reply, "I'm a voice program, still learning to talk.");
        assert_eq!(what.sources, vec!["phrase:what are you".to_string()]);
        assert_eq!(speech_text(&what.reply, &what.sources), what.reply);
        let here = mind.turn("how are you").unwrap();
        assert_eq!(here.reply, "I'm here.");
        assert_eq!(here.answer_source(), "phrase");
        assert!(!here.reply.contains("doing well"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_long_card_keeps_its_text_and_speech_is_the_first_sentence() {
        let dir = std::env::temp_dir().join(format!(
            "horbm-mind-water-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(dir.join("horbm")).unwrap();
        std::fs::write(
            dir.join("horbm").join("fixture-water.json"),
            r#"{
  "id": "fixture-water",
  "title": "Water",
  "section": "horbm",
  "category": "fixture",
  "summary": "Water is a liquid. It covers most of the Earth.",
  "body": "Water is a liquid. It covers most of the Earth. The rest is land.",
  "claim_type": "fact",
  "sources": [{"title": "Galion knowledge fixture", "url": "https://github.com/galion-studio/galion-knowledge", "author": "Galion Labs", "date": "2026-11-18", "accessed": "2026-11-22"}],
  "evidence_strength": "strong",
  "said_by": "Galion Labs",
  "as_of_date": "2026-11-18",
  "status": "draft",
  "contested_views": [],
  "related": [],
  "aliases": ["water"]
}
"#,
        )
        .unwrap();
        let mut mind = HorbmMind::open(&dir);
        let hit = mind.turn("what is water").unwrap();
        assert!(hit
            .sources
            .iter()
            .any(|source| source == "card:fixture-water"));
        assert_eq!(hit.answer_source(), "card");
        assert!(hit.reply.contains("Water is a liquid."));
        assert!(hit.reply.contains("It covers most of the Earth."));
        let spoken = speech_text(&hit.reply, &hit.sources);
        assert_eq!(spoken, "Water is a liquid.");
        assert_ne!(spoken, hit.reply);
        assert!(!spoken.contains("Earth"));
        let draft = mind.draft_line("what is water").unwrap();
        assert_eq!(draft.0, "fixture-water");
        assert_eq!(draft.1, "Water is a liquid.");
        let kettle_line = "The kettle is on the stove.";
        assert_eq!(
            speech_text(kettle_line, &["card:kettle".into()]),
            kettle_line
        );
        let human =
            "I'm artificial mind by GalionLabs. Not human, a new kind of mind, first of many.";
        assert_eq!(
            speech_text(human, &["phrase:am i talking to a human".into()]),
            human
        );
        assert_eq!(
            speech_text(
                "Dr. Jane found water. More follows.",
                &["card:water".into()]
            ),
            "Dr. Jane found water."
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        names.sort();
        names
    }
}
