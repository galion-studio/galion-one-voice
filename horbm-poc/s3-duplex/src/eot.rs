//! End-of-turn. Thresholds are `crates/horbm-ear/eot.toml`, compiled there
//! with `include_str`. The branches match `Scorer::decide` and
//! `classify_listen` in `crates/horbm-ear/src/eot.rs`.
//!
//! A filler or an unfinished word holds until the sentence pause (720
//! unless [`Scorer::set_hold_ms`] says otherwise). A strong fall or a
//! question rise yields at `yield_pause_ms` (80). A mild fall yields at
//! `mild_pause_ms` (160). A flat contour holds until the sentence pause.
//! "you" at the end of a longer line ("how are you") is that line, not
//! an unfinished word, so a rise is not thrown away. The nod slot is
//! only a mild fall on the first quiet frame.

use std::collections::VecDeque;

use crate::prosody::Cue;

pub const FALL_SEMITONES: f32 = 1.2;
pub const STRONG_FALL_SEMITONES: f32 = 4.0;
pub const RISE_SEMITONES: f32 = 1.5;
pub const ENERGY_RATIO: f32 = 0.65;
pub const YIELD_PAUSE_MS: u32 = 80;
pub const MILD_PAUSE_MS: u32 = 160;
pub const HOLD_PAUSE_MS: u32 = 720;
pub const MIN_VOICED: usize = 3;
pub const TRAIL: usize = 4;
pub const PACE_MIN_HZ: f32 = 1.5;
pub const PACE_DROP_RATIO: f32 = 0.5;

const FILLERS: &[&str] = &["um", "uh", "er", "erm", "hmm", "ah", "uhm", "umm", "mm"];
const UNFINISHED: &[&str] = &[
    "and", "but", "or", "so", "because", "cause", "the", "a", "an", "to", "of", "in", "on", "at",
    "with", "for", "from", "my", "your", "his", "her", "their", "our", "like", "that", "which",
    "who", "if", "when", "while", "then", "is", "are", "was", "were", "i", "i'm", "we", "you",
    "it's", "this", "about", "into", "than", "as", "by", "not", "very",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnMsg {
    Hold,
    Yield { question: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListenCue {
    None,
    ClauseFall,
    QuestionRise,
    Filler,
}

#[derive(Clone, Copy, Debug)]
struct Voiced {
    f0: f32,
    energy: f32,
    rate: f32,
}

#[derive(Clone, Debug)]
pub struct Scorer {
    tail: VecDeque<Voiced>,
    gap_ms: u32,
    listen: ListenCue,
    /// Flat contour and a real unfinished word. 720 matches `eot.toml`.
    /// The live server sets this to the sentence pause (500–700 ms).
    hold_ms: u32,
}

impl Default for Scorer {
    fn default() -> Self {
        Self::new()
    }
}

impl Scorer {
    pub fn new() -> Self {
        Self {
            tail: VecDeque::new(),
            gap_ms: 0,
            listen: ListenCue::None,
            hold_ms: HOLD_PAUSE_MS,
        }
    }

    /// Sentence pause, snapped to the 80 ms frame. Clamped to 480–720.
    pub fn set_hold_ms(&mut self, ms: u32) {
        let snapped = (ms / 80) * 80;
        self.hold_ms = snapped.clamp(480, HOLD_PAUSE_MS);
    }

    /// Drop the contour from the previous take.
    pub fn reset(&mut self) {
        self.tail.clear();
        self.gap_ms = 0;
        self.listen = ListenCue::None;
    }

    pub fn listen(&self) -> ListenCue {
        self.listen
    }

    pub fn push(&mut self, cue: Cue, partial: &str) -> TurnMsg {
        if cue.voiced {
            if cue.f0_hz.is_finite() && cue.f0_hz > 0.0 && cue.energy.is_finite() {
                if self.gap_ms >= YIELD_PAUSE_MS {
                    self.tail.clear();
                }
                self.tail.push_back(Voiced {
                    f0: cue.f0_hz,
                    energy: cue.energy.max(0.0),
                    rate: if cue.speaking_rate_hz.is_finite() {
                        cue.speaking_rate_hz.max(0.0)
                    } else {
                        0.0
                    },
                });
                while self.tail.len() > TRAIL {
                    self.tail.pop_front();
                }
            }
            self.gap_ms = 0;
            self.listen = ListenCue::None;
            return TurnMsg::Hold;
        }
        self.gap_ms = cue.pause_ms;
        let turn = self.decide(partial, cue.pause_ms);
        self.listen = self.classify_listen(partial, cue.pause_ms, turn);
        turn
    }

    fn decide(&self, partial: &str, pause_ms: u32) -> TurnMsg {
        if partial.trim().is_empty() {
            return TurnMsg::Hold;
        }
        let word = last_word(partial);
        let holding = word
            .as_deref()
            .is_some_and(|word| holds_line(word, partial));
        if holding && pause_ms < self.hold_ms {
            return TurnMsg::Hold;
        }
        if holding && pause_ms >= self.hold_ms {
            return TurnMsg::Yield { question: false };
        }
        if word.is_none() || self.tail.len() < MIN_VOICED {
            return TurnMsg::Hold;
        }
        let Some((semis, energy_drop, pace_drop)) = self.contour() else {
            return TurnMsg::Hold;
        };
        let strong = semis <= -STRONG_FALL_SEMITONES && energy_drop;
        let mild = semis <= -FALL_SEMITONES && energy_drop && !pace_drop;
        let question = semis >= RISE_SEMITONES;
        if strong && pause_ms >= YIELD_PAUSE_MS {
            return TurnMsg::Yield { question: false };
        }
        if question && pause_ms >= YIELD_PAUSE_MS {
            return TurnMsg::Yield { question: true };
        }
        if mild && pause_ms >= MILD_PAUSE_MS {
            return TurnMsg::Yield { question: false };
        }
        if pause_ms >= self.hold_ms {
            return TurnMsg::Yield { question: false };
        }
        TurnMsg::Hold
    }

    fn contour(&self) -> Option<(f32, bool, bool)> {
        if self.tail.len() < MIN_VOICED {
            return None;
        }
        let early = self.tail.front().map(|sample| sample.f0).unwrap_or(0.0);
        let late = self.tail.back().copied().unwrap_or(Voiced {
            f0: 0.0,
            energy: 0.0,
            rate: 0.0,
        });
        let semis = semitones(early, late.f0);
        let peak = self
            .tail
            .iter()
            .map(|sample| sample.energy)
            .fold(0.0f32, f32::max)
            .max(1.0e-6);
        let energy_drop = late.energy / peak <= ENERGY_RATIO;
        let pace_drop = pace_dropped(&self.tail);
        Some((semis, energy_drop, pace_drop))
    }

    fn classify_listen(&self, partial: &str, pause_ms: u32, turn: TurnMsg) -> ListenCue {
        if !matches!(turn, TurnMsg::Hold) || pause_ms == 0 {
            return ListenCue::None;
        }
        let Some(word) = last_word(partial) else {
            return ListenCue::None;
        };
        if holds_line(&word, partial) {
            return ListenCue::Filler;
        }
        let Some((semis, energy_drop, pace_drop)) = self.contour() else {
            return ListenCue::None;
        };
        if semis >= RISE_SEMITONES {
            return ListenCue::QuestionRise;
        }
        let fell = semis <= -FALL_SEMITONES && energy_drop && !pace_drop;
        if fell && pause_ms >= YIELD_PAUSE_MS && pause_ms < MILD_PAUSE_MS {
            return ListenCue::ClauseFall;
        }
        ListenCue::None
    }
}

fn pace_dropped(tail: &VecDeque<Voiced>) -> bool {
    let Some(early) = tail.front() else {
        return false;
    };
    let Some(late) = tail.back() else {
        return false;
    };
    early.rate >= PACE_MIN_HZ && late.rate <= early.rate * PACE_DROP_RATIO
}

fn semitones(early_hz: f32, late_hz: f32) -> f32 {
    if early_hz <= 1.0 || late_hz <= 1.0 {
        return 0.0;
    }
    12.0 * (late_hz / early_hz).ln() / std::f32::consts::LN_2
}

fn holds_line(word: &str, partial: &str) -> bool {
    if FILLERS.contains(&word) {
        return true;
    }
    if !UNFINISHED.contains(&word) {
        return false;
    }
    // "you" closes "how are you" and "where you". Holding it forced the
    // 720 ms pause even when the pitch had already risen. A lone "you"
    // is still unfinished.
    if word == "you" {
        return partial.split_whitespace().count() < 2;
    }
    true
}

fn last_word(partial: &str) -> Option<String> {
    let raw = partial.split_whitespace().last()?;
    let trimmed = raw.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '\'');
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_ascii_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voiced(f0: f32, energy: f32) -> Cue {
        Cue {
            voiced: true,
            f0_hz: f0,
            energy,
            speaking_rate_hz: 3.0,
            pause_ms: 0,
        }
    }

    fn quiet(pause_ms: u32) -> Cue {
        Cue {
            voiced: false,
            f0_hz: 0.0,
            energy: 0.0,
            speaking_rate_hz: 0.0,
            pause_ms,
        }
    }

    #[test]
    fn a_strong_fall_yields_at_80_ms_and_a_mild_fall_waits_for_160() {
        let mut strong = Scorer::new();
        for (f0, energy) in [
            (230.0, 8_000.0),
            (200.0, 7_000.0),
            (175.0, 4_000.0),
            (155.0, 2_000.0),
        ] {
            assert_eq!(strong.push(voiced(f0, energy), "kettle"), TurnMsg::Hold);
        }
        assert_eq!(
            strong.push(quiet(80), "kettle"),
            TurnMsg::Yield { question: false }
        );
        assert_eq!(strong.listen(), ListenCue::None);

        let mut mild = Scorer::new();
        for (f0, energy) in [
            (200.0, 8_000.0),
            (196.0, 8_000.0),
            (188.0, 7_000.0),
            (180.0, 4_000.0),
        ] {
            assert_eq!(mild.push(voiced(f0, energy), "kettle"), TurnMsg::Hold);
        }
        assert_eq!(mild.push(quiet(80), "kettle"), TurnMsg::Hold);
        assert_eq!(mild.listen(), ListenCue::ClauseFall);
        assert_eq!(
            mild.push(quiet(160), "kettle"),
            TurnMsg::Yield { question: false }
        );
    }

    #[test]
    fn an_unfinished_word_holds_through_a_short_pause() {
        let mut scorer = Scorer::new();
        for (f0, energy) in [
            (230.0, 8_000.0),
            (200.0, 7_000.0),
            (175.0, 4_000.0),
            (155.0, 2_000.0),
        ] {
            scorer.push(voiced(f0, energy), "the kettle and");
        }
        assert_eq!(scorer.push(quiet(160), "the kettle and"), TurnMsg::Hold);
        assert_eq!(scorer.listen(), ListenCue::Filler);
        assert_eq!(
            scorer.push(quiet(720), "the kettle and"),
            TurnMsg::Yield { question: false }
        );
    }

    #[test]
    fn how_are_you_is_not_an_unfinished_word() {
        let mut scorer = Scorer::new();
        // Rising "where you". The last word used to take the 720 ms hold.
        for (f0, energy) in [
            (180.0, 8_000.0),
            (190.0, 7_000.0),
            (210.0, 6_000.0),
            (240.0, 5_000.0),
        ] {
            assert_eq!(scorer.push(voiced(f0, energy), "where you"), TurnMsg::Hold);
        }
        assert_eq!(
            scorer.push(quiet(80), "where you"),
            TurnMsg::Yield { question: true }
        );
        assert_eq!(scorer.push(quiet(80), "you"), TurnMsg::Hold);
    }

    #[test]
    fn the_sentence_pause_can_move_inside_the_500_to_700_band() {
        let mut scorer = Scorer::new();
        scorer.set_hold_ms(640);
        for (f0, energy) in [
            (200.0, 8_000.0),
            (200.0, 8_000.0),
            (200.0, 8_000.0),
            (200.0, 8_000.0),
        ] {
            scorer.push(voiced(f0, energy), "where is the kettle");
        }
        assert_eq!(scorer.push(quiet(560), "where is the kettle"), TurnMsg::Hold);
        assert_eq!(
            scorer.push(quiet(640), "where is the kettle"),
            TurnMsg::Yield { question: false }
        );
    }
}
