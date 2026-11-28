//! Prosody the brain already computed, packed so [`crate::AnswerLine`] stays `Eq`.
//!
//! 1000 milli is rate or energy 1.0. 100 centi is one semitone. A miss and a
//! resting turn stay [`SpeechColor::NEUTRAL`], so the mouth does not invent a mood.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeechColor {
    pub rate_milli: i32,
    pub energy_milli: i32,
    pub pitch_centi: i32,
    pub pause_ms: u32,
}

impl SpeechColor {
    pub const NEUTRAL: Self = Self {
        rate_milli: 1000,
        energy_milli: 1000,
        pitch_centi: 0,
        pause_ms: 0,
    };

    pub fn from_knobs(rate: f32, energy: f32, pitch_st: f32, pause_ms: f32) -> Self {
        Self {
            rate_milli: milli(rate),
            energy_milli: milli(energy),
            pitch_centi: centi(pitch_st),
            pause_ms: pause_u(pause_ms),
        }
    }

    pub fn rate(self) -> f32 {
        self.rate_milli as f32 / 1000.0
    }

    pub fn energy(self) -> f32 {
        self.energy_milli as f32 / 1000.0
    }

    pub fn pitch_st(self) -> f32 {
        self.pitch_centi as f32 / 100.0
    }
}

impl Default for SpeechColor {
    fn default() -> Self {
        Self::NEUTRAL
    }
}

fn milli(value: f32) -> i32 {
    if !value.is_finite() || value <= 0.0 {
        return 1000;
    }
    (value * 1000.0).round().clamp(500.0, 2000.0) as i32
}

fn centi(value: f32) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    (value * 100.0).round().clamp(-800.0, 800.0) as i32
}

fn pause_u(value: f32) -> u32 {
    if !value.is_finite() || value <= 0.0 {
        return 0;
    }
    value.clamp(0.0, 400.0) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_resting_turn_is_neutral_and_a_nan_does_not_stick() {
        assert_eq!(
            SpeechColor::from_knobs(1.0, 1.0, 0.0, 0.0),
            SpeechColor::NEUTRAL
        );
        let bad = SpeechColor::from_knobs(f32::NAN, f32::NAN, f32::NAN, f32::NAN);
        assert_eq!(bad, SpeechColor::NEUTRAL);
        let fast = SpeechColor::from_knobs(1.2, 0.9, 1.55, 40.0);
        assert_eq!(fast.rate_milli, 1200);
        assert_eq!(fast.pitch_centi, 155);
        assert_eq!(fast.pause_ms, 40);
    }
}
