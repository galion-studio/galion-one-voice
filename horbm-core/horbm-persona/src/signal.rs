// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Live signal snapshots: one 80 ms VAD vector, or text-turn pacing.
//!
//! Ranges and the coarse label match `galion-emotion` `EmotionFrame`.
//! Text pacing never writes a valence.

/// Heartbeat period. Same quantum as `LOCKS.toml` `[clock] frame_ms`.
pub const FRAME_MS: u32 = 80;
/// Below this confidence a frame is unknown, not a feeling.
pub const CONFIDENCE_FLOOR: f32 = 0.2;

/// Coarse label derived from VAD. Same cuts as `galion-emotion`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Affect {
    /// No strong cue, or confidence under the floor.
    Neutral,
    /// Low arousal, valence not negative.
    Calm,
    /// Positive valence, moderate arousal.
    Joy,
    /// Positive valence, high arousal.
    Excited,
    /// Negative valence, mid arousal.
    Sad,
    /// Negative valence, low arousal.
    Tired,
    /// Negative valence, high arousal, dominance at or above 0.5.
    Angry,
    /// Negative valence, high arousal, dominance under 0.5.
    Anxious,
}

/// One 80 ms emotion snapshot. Dimensional first, label second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EmotionVector {
    /// −1.0 (negative) .. +1.0 (positive).
    pub valence: f32,
    /// 0.0 (calm) .. 1.0 (aroused).
    pub arousal: f32,
    /// 0.0 (submissive) .. 1.0 (dominant).
    pub dominance: f32,
    /// 0.0 .. 1.0. Below [`CONFIDENCE_FLOOR`] the reading is unknown.
    pub confidence: f32,
}

impl EmotionVector {
    /// A present vector with full confidence. Use when the host has a consented frame.
    pub const fn new(valence: f32, arousal: f32, dominance: f32) -> Self {
        Self { valence, arousal, dominance, confidence: 1.0 }
    }

    /// Clamp into legal ranges. NaN becomes the neutral rest value.
    pub fn clamped(self) -> Self {
        fn c(x: f32, lo: f32, hi: f32, d: f32) -> f32 {
            if x.is_finite() {
                x.clamp(lo, hi)
            } else {
                d
            }
        }
        Self {
            valence: c(self.valence, -1.0, 1.0, 0.0),
            arousal: c(self.arousal, 0.0, 1.0, 0.3),
            dominance: c(self.dominance, 0.0, 1.0, 0.5),
            confidence: c(self.confidence, 0.0, 1.0, 0.0),
        }
    }

    /// Coarse label. Confidence under [`CONFIDENCE_FLOOR`] is [`Affect::Neutral`].
    pub fn label(self) -> Affect {
        let f = self.clamped();
        if f.confidence < CONFIDENCE_FLOOR {
            return Affect::Neutral;
        }
        let (v, a) = (f.valence, f.arousal);
        if v >= 0.25 && a >= 0.6 {
            Affect::Excited
        } else if v >= 0.25 {
            Affect::Joy
        } else if v <= -0.25 && a >= 0.6 && f.dominance >= 0.5 {
            Affect::Angry
        } else if v <= -0.25 && a >= 0.6 {
            Affect::Anxious
        } else if v <= -0.25 && a < 0.35 {
            Affect::Tired
        } else if v <= -0.25 {
            Affect::Sad
        } else if a < 0.25 {
            Affect::Calm
        } else {
            Affect::Neutral
        }
    }
}

/// Text-turn pacing. Cadence only. No invented emotion.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextPacing {
    /// How long the user turn took, ms.
    pub turn_ms: u32,
    /// Characters in the user turn.
    pub chars: u16,
    /// Silence before this turn, ms.
    pub gap_ms: u32,
}

impl TextPacing {
    /// Characters per second. A zero-length turn uses 1 ms so the divide is defined.
    pub fn chars_per_sec(self) -> f32 {
        let ms = self.turn_ms.max(1) as f32;
        (self.chars as f32) * 1000.0 / ms
    }

    /// Clamp pathological host values. Does not invent a VAD score.
    pub fn clamped(self) -> Self {
        Self {
            turn_ms: self.turn_ms.min(120_000),
            chars: self.chars.min(4_000),
            gap_ms: self.gap_ms.min(30_000),
        }
    }
}

/// One live reading for a turn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LiveSignal {
    /// Consented 80 ms emotion vector.
    Emotion(EmotionVector),
    /// Text-only turn. Pacing metrics, no VAD.
    Text(TextPacing),
    /// No reading (no consent, or nothing measured).
    Absent,
}

impl LiveSignal {
    /// Clamp whichever snapshot is present.
    pub fn clamped(self) -> Self {
        match self {
            LiveSignal::Emotion(v) => LiveSignal::Emotion(v.clamped()),
            LiveSignal::Text(t) => LiveSignal::Text(t.clamped()),
            LiveSignal::Absent => LiveSignal::Absent,
        }
    }
}

/// Empathy weight from a live emotion vector.
///
/// `e = confidence · clamp(−valence / 0.6, 0, 1)` when the label is Sad, Tired,
/// Anxious or Angry. Otherwise 0, including no vector and confidence under the
/// floor. Same rule as `galion-emotion::empathy_weight`.
pub fn empathy_weight(caller: Option<&EmotionVector>) -> f32 {
    let Some(c) = caller else { return 0.0 };
    let c = c.clamped();
    match c.label() {
        Affect::Sad | Affect::Tired | Affect::Anxious | Affect::Angry => {
            let mag = (-c.valence / 0.6).clamp(0.0, 1.0);
            (c.confidence * mag).clamp(0.0, 1.0)
        }
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_clock_is_80ms() {
        assert_eq!(FRAME_MS, 80);
    }

    #[test]
    fn clamp_handles_out_of_range_and_nan() {
        let x = EmotionVector { valence: 5.0, arousal: -1.0, dominance: f32::NAN, confidence: 2.0 }.clamped();
        assert_eq!(x.valence, 1.0);
        assert_eq!(x.arousal, 0.0);
        assert_eq!(x.dominance, 0.5);
        assert_eq!(x.confidence, 1.0);
    }

    #[test]
    fn labels_match_galion_emotion_cuts() {
        assert_eq!(EmotionVector::new(0.8, 0.9, 0.5).label(), Affect::Excited);
        assert_eq!(EmotionVector::new(0.5, 0.3, 0.5).label(), Affect::Joy);
        assert_eq!(EmotionVector::new(-0.7, 0.9, 0.8).label(), Affect::Angry);
        assert_eq!(EmotionVector::new(-0.7, 0.9, 0.2).label(), Affect::Anxious);
        assert_eq!(EmotionVector::new(-0.5, 0.1, 0.5).label(), Affect::Tired);
        assert_eq!(EmotionVector::new(-0.5, 0.5, 0.5).label(), Affect::Sad);
        assert_eq!(EmotionVector::new(0.0, 0.1, 0.5).label(), Affect::Calm);
        let unsure = EmotionVector { confidence: 0.1, ..EmotionVector::new(-0.9, 0.9, 0.9) };
        assert_eq!(unsure.label(), Affect::Neutral);
    }

    #[test]
    fn empathy_weight_answers_distress_and_ignores_joy() {
        let tired = EmotionVector::new(-0.6, 0.2, 0.4);
        assert!((empathy_weight(Some(&tired)) - 1.0).abs() < 1e-6);
        let joy = EmotionVector::new(0.8, 0.4, 0.5);
        assert_eq!(empathy_weight(Some(&joy)), 0.0);
        assert_eq!(empathy_weight(None), 0.0);
        let unsure = EmotionVector { confidence: 0.1, ..EmotionVector::new(-0.9, 0.9, 0.9) };
        assert_eq!(empathy_weight(Some(&unsure)), 0.0);
    }

    #[test]
    fn text_pacing_is_cadence_not_valence() {
        let slow = TextPacing { turn_ms: 4_000, chars: 20, gap_ms: 2_000 }.clamped();
        let fast = TextPacing { turn_ms: 500, chars: 20, gap_ms: 100 }.clamped();
        assert!(slow.chars_per_sec() < fast.chars_per_sec());
        let wild = TextPacing { turn_ms: u32::MAX, chars: u16::MAX, gap_ms: u32::MAX }.clamped();
        assert_eq!(wild.turn_ms, 120_000);
        assert_eq!(wild.chars, 4_000);
        assert_eq!(wild.gap_ms, 30_000);
    }
}
