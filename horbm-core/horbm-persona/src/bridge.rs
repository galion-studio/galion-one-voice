// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Map mode + live signal onto structural response parameters.
//!
//! No reply text. High empathy weight lengthens the pause, shortens the
//! sentence budget, and pulls the accent toward heather.

use crate::mode::CompanionMode;
use crate::oklch::{empathy_at, Oklch};
use crate::signal::{empathy_weight, EmotionVector, LiveSignal, TextPacing};
use crate::{
    JARVIS_MAX_SENTENCES, JARVIS_PAUSE_E0_MS, JARVIS_PAUSE_E1_MS, MAX_SENTENCES_CAP, PAUSE_MAX_MS,
    SAMANTHA_MAX_SENTENCES, SAMANTHA_PAUSE_E0_MS, SAMANTHA_PAUSE_E1_MS,
};

/// Structural parameters for one reply. No words.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResponseParams {
    /// How many sentences the turn may spend. 1..=4.
    pub max_sentences: u8,
    /// Pause before speaking, ms. 0..=400.
    pub pause_ms: u16,
    /// 0 = spacious / curious, 1 = terse / command.
    pub directness: f32,
    /// Wash / UI accent from the live empathy weight.
    pub ui_accent_oklch: Oklch,
}

impl ResponseParams {
    /// Clamp every field into its documented range.
    pub fn clamped(self) -> Self {
        let directness = if self.directness.is_finite() { self.directness.clamp(0.0, 1.0) } else { 0.5 };
        Self {
            max_sentences: self.max_sentences.clamp(1, MAX_SENTENCES_CAP),
            pause_ms: self.pause_ms.min(PAUSE_MAX_MS),
            directness,
            ui_accent_oklch: self.ui_accent_oklch.clamped(),
        }
    }
}

/// Resting directness for Samantha. Curious, not terse.
pub const SAMANTHA_DIRECTNESS: f32 = 0.42;
/// Resting directness for Jarvis. Command brevity.
pub const JARVIS_DIRECTNESS: f32 = 0.92;

/// Slow text cadence, characters per second. Below this, lengthen the pause.
pub const SLOW_CADENCE: f32 = 8.0;
/// Brisk text cadence, characters per second. Above this, raise directness a little.
pub const FAST_CADENCE: f32 = 18.0;
/// Gap that counts as a long pause before the turn, ms.
pub const LONG_GAP_MS: u32 = 1_500;

/// One-shot mapping. Same inputs, same outputs.
pub fn bridge(mode: CompanionMode, signal: LiveSignal) -> ResponseParams {
    Bridge::new(mode).apply(signal)
}

/// Detect mode from the user turn, then map the live signal.
pub fn respond(user_text: &str, signal: LiveSignal) -> ResponseParams {
    bridge(crate::mode::detect_mode(user_text), signal)
}

/// Stateful helper that remembers the last mode. Mapping itself is pure.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bridge {
    mode: CompanionMode,
}

impl Bridge {
    /// Start in `mode`.
    pub fn new(mode: CompanionMode) -> Self {
        Self { mode }
    }

    /// Conversational rest.
    pub fn samantha() -> Self {
        Self::new(CompanionMode::Samantha)
    }

    /// Current mode.
    pub fn mode(self) -> CompanionMode {
        self.mode
    }

    /// Switch mode from the latest user turn.
    pub fn observe_text(&mut self, user_text: &str) {
        self.mode = crate::mode::detect_mode(user_text);
    }

    /// Map a live signal under the current mode.
    pub fn apply(self, signal: LiveSignal) -> ResponseParams {
        map(self.mode, signal.clamped()).clamped()
    }
}

fn map(mode: CompanionMode, signal: LiveSignal) -> ResponseParams {
    let (e, text) = match signal {
        LiveSignal::Emotion(v) => (empathy_weight(Some(&v)), None),
        LiveSignal::Text(t) => (0.0, Some(t)),
        LiveSignal::Absent => (0.0, None),
    };
    let mut params = rest(mode, e);
    if let Some(t) = text {
        apply_text_pacing(mode, t, &mut params);
    }
    params.ui_accent_oklch = empathy_at(e);
    params
}

fn rest(mode: CompanionMode, e: f32) -> ResponseParams {
    let e = if e.is_finite() { e.clamp(0.0, 1.0) } else { 0.0 };
    match mode {
        CompanionMode::Samantha => {
            let pause = lerp_u16(SAMANTHA_PAUSE_E0_MS, SAMANTHA_PAUSE_E1_MS, e);
            let sentences = if e >= 0.5 { 1 } else { SAMANTHA_MAX_SENTENCES };
            // Distress: less push, more room. Directness eases down with e.
            let directness = SAMANTHA_DIRECTNESS * (1.0 - 0.25 * e);
            ResponseParams {
                max_sentences: sentences,
                pause_ms: pause,
                directness,
                ui_accent_oklch: empathy_at(e),
            }
        }
        CompanionMode::Jarvis => {
            let pause = lerp_u16(JARVIS_PAUSE_E0_MS, JARVIS_PAUSE_E1_MS, e);
            ResponseParams {
                max_sentences: JARVIS_MAX_SENTENCES,
                pause_ms: pause,
                directness: JARVIS_DIRECTNESS,
                ui_accent_oklch: empathy_at(e),
            }
        }
    }
}

fn apply_text_pacing(mode: CompanionMode, pacing: TextPacing, params: &mut ResponseParams) {
    let cadence = pacing.chars_per_sec();
    let slow = cadence < SLOW_CADENCE || pacing.gap_ms >= LONG_GAP_MS;
    let fast = cadence > FAST_CADENCE && pacing.gap_ms < LONG_GAP_MS;
    if slow {
        let extra = match mode {
            CompanionMode::Samantha => 80,
            CompanionMode::Jarvis => 40,
        };
        params.pause_ms = params.pause_ms.saturating_add(extra);
    }
    if fast {
        params.directness = (params.directness + 0.06).min(1.0);
    }
}

fn lerp_u16(a: u16, b: u16, t: f32) -> u16 {
    let t = if t.is_finite() { t.clamp(0.0, 1.0) } else { 0.0 };
    (a as f32 + (b as f32 - a as f32) * t).round() as u16
}

/// Empathy weight of an optional emotion vector. Text and absence yield 0.
pub fn signal_empathy(signal: LiveSignal) -> f32 {
    match signal.clamped() {
        LiveSignal::Emotion(v) => empathy_weight(Some(&v)),
        LiveSignal::Text(_) | LiveSignal::Absent => 0.0,
    }
}

/// Convenience: emotion snapshot with full confidence.
pub fn emotion(valence: f32, arousal: f32, dominance: f32) -> LiveSignal {
    LiveSignal::Emotion(EmotionVector::new(valence, arousal, dominance))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oklch::{EMPATHY_OKLCH, NEUTRAL_OKLCH};
    use crate::signal::FRAME_MS;
    use crate::CANNED_EMPATHY;

    fn tired() -> LiveSignal {
        LiveSignal::Emotion(EmotionVector::new(-0.6, 0.2, 0.4))
    }

    fn joy() -> LiveSignal {
        LiveSignal::Emotion(EmotionVector::new(0.8, 0.4, 0.5))
    }

    #[test]
    fn rest_columns_match_the_voice_drafts() {
        let s = bridge(CompanionMode::Samantha, LiveSignal::Absent);
        assert_eq!(s.max_sentences, 2);
        assert_eq!(s.pause_ms, 0);
        assert!((s.directness - SAMANTHA_DIRECTNESS).abs() < 1e-6);
        assert_eq!(s.ui_accent_oklch, NEUTRAL_OKLCH);

        let j = bridge(CompanionMode::Jarvis, LiveSignal::Absent);
        assert_eq!(j.max_sentences, 1);
        assert_eq!(j.pause_ms, 80);
        assert!((j.directness - JARVIS_DIRECTNESS).abs() < 1e-6);
        assert_eq!(j.ui_accent_oklch, NEUTRAL_OKLCH);
        assert!(j.directness > s.directness);
        assert!(j.pause_ms > s.pause_ms);
    }

    #[test]
    fn tired_caller_raises_pause_and_heather_without_a_script() {
        assert!(!CANNED_EMPATHY);
        let s = bridge(CompanionMode::Samantha, tired());
        assert_eq!(s.max_sentences, 1);
        assert_eq!(s.pause_ms, 250);
        assert_eq!(s.ui_accent_oklch, EMPATHY_OKLCH);
        assert!(s.directness < SAMANTHA_DIRECTNESS);

        let j = bridge(CompanionMode::Jarvis, tired());
        assert_eq!(j.max_sentences, 1);
        assert_eq!(j.pause_ms, 120);
        assert_eq!(j.ui_accent_oklch, EMPATHY_OKLCH);
        assert!(j.pause_ms < s.pause_ms);
    }

    #[test]
    fn joy_does_not_raise_empathy_weight() {
        let s = bridge(CompanionMode::Samantha, joy());
        assert_eq!(s.ui_accent_oklch, NEUTRAL_OKLCH);
        assert_eq!(s.pause_ms, 0);
        assert_eq!(s.max_sentences, 2);
        assert_eq!(signal_empathy(joy()), 0.0);
    }

    #[test]
    fn command_text_selects_jarvis_brevity() {
        let p = respond("open the browser", LiveSignal::Absent);
        assert_eq!(p.max_sentences, 1);
        assert_eq!(p.pause_ms, 80);
        assert!((p.directness - JARVIS_DIRECTNESS).abs() < 1e-6);

        let chat = respond("I was thinking about the harbour", LiveSignal::Absent);
        assert_eq!(chat.max_sentences, 2);
        assert_eq!(chat.pause_ms, 0);
    }

    #[test]
    fn mode_switch_is_reversible() {
        let mut b = Bridge::samantha();
        assert_eq!(b.mode(), CompanionMode::Samantha);
        b.observe_text("mute");
        assert_eq!(b.mode(), CompanionMode::Jarvis);
        let cmd = b.apply(LiveSignal::Absent);
        assert_eq!(cmd.max_sentences, 1);
        b.observe_text("that was useful, thank you");
        assert_eq!(b.mode(), CompanionMode::Samantha);
        let chat = b.apply(LiveSignal::Absent);
        assert_eq!(chat.max_sentences, 2);
    }

    #[test]
    fn live_signal_bounds_hold_for_wild_inputs() {
        let wild = LiveSignal::Emotion(EmotionVector {
            valence: f32::NAN,
            arousal: 99.0,
            dominance: -4.0,
            confidence: f32::INFINITY,
        });
        for mode in [CompanionMode::Samantha, CompanionMode::Jarvis] {
            let p = bridge(mode, wild);
            assert!((1..=4).contains(&p.max_sentences));
            assert!(p.pause_ms <= PAUSE_MAX_MS);
            assert!((0.0..=1.0).contains(&p.directness));
            assert!(p.ui_accent_oklch.l.is_finite());
            assert!((0.0..=1.0).contains(&p.ui_accent_oklch.l));
        }
        let text = LiveSignal::Text(TextPacing { turn_ms: 0, chars: u16::MAX, gap_ms: u32::MAX });
        let p = bridge(CompanionMode::Samantha, text);
        assert!(p.pause_ms <= PAUSE_MAX_MS);
        assert_eq!(p.ui_accent_oklch, NEUTRAL_OKLCH, "text pacing does not invent empathy colour");
    }

    #[test]
    fn text_only_slow_turn_lengthens_pause_and_keeps_e_zero() {
        let slow = LiveSignal::Text(TextPacing { turn_ms: 5_000, chars: 12, gap_ms: 200 });
        let rest = bridge(CompanionMode::Samantha, LiveSignal::Absent);
        let paced = bridge(CompanionMode::Samantha, slow);
        assert!(paced.pause_ms > rest.pause_ms);
        assert_eq!(paced.ui_accent_oklch, NEUTRAL_OKLCH);
        assert_eq!(signal_empathy(slow), 0.0);

        let fast = LiveSignal::Text(TextPacing { turn_ms: 400, chars: 20, gap_ms: 80 });
        let brisk = bridge(CompanionMode::Samantha, fast);
        assert!(brisk.directness > rest.directness);
        assert_eq!(brisk.ui_accent_oklch, NEUTRAL_OKLCH);
    }

    #[test]
    fn mapping_is_deterministic() {
        let a = respond("set a timer", tired());
        let b = respond("set a timer", tired());
        assert_eq!(a, b);
        assert_eq!(FRAME_MS, 80);
    }

    #[test]
    fn source_has_no_canned_empathy_lines() {
        let files = [
            include_str!("lib.rs"),
            include_str!("bridge.rs"),
            include_str!("mode.rs"),
            include_str!("oklch.rs"),
            include_str!("signal.rs"),
        ];
        for src in files {
            let code = src.split("#[cfg(test)]").next().unwrap_or(src).to_ascii_lowercase();
            for line in [
                "i hear you",
                "that sounds so hard",
                "i'm here for you",
                "take a deep breath",
                "i know this is difficult",
                "i'm worried about you",
            ] {
                assert!(!code.contains(line), "{line}");
            }
            assert!(!code.contains("cuda"));
            assert!(!code.contains("gguf"));
        }
    }
}
