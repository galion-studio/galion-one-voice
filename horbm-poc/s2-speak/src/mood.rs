// SPDX-License-Identifier: MIT
//! Mood knobs for one utterance.
//!
//! `neutral` is `MoodMeta::RESTING` in `horbm/crates/horbm/src/brain.rs`:
//! rate 1, pitch 0, pause 0. It is not the expressor's neutral-warm frame.
//!
//! Every other name is a caller point inside `EmotionFrame::label`
//! (`galion-emotion/src/frame.rs`), then `StubExpressor::respond` and
//! `ProsodyExpressor::plan` (`galion-emotion/src/express.rs`). The point inside
//! a label region is chosen here. The formulas are theirs. Warmth is not
//! copied onto CHIMERA: that field is not a measured breathiness.
//!
//! `Brain::apply_prosody` multiplies a rate by a dialogue lean and clamps the
//! product to 0.80..=1.30, and adds pause up to 400 ms. `--rate` and
//! `--pitch-st` replace the mood value. They are not a second lean.

/// Resolved knobs. `rate` > 1 is faster, as in CHIMERA `PlanOptions`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Prosody {
    pub mood: &'static str,
    pub rate: f64,
    pub pitch_st: f64,
    pub energy: f64,
    pub pre_pause_ms: u32,
}

impl Prosody {
    pub const NEUTRAL: Prosody = Prosody {
        mood: "neutral",
        rate: 1.0,
        pitch_st: 0.0,
        energy: 1.0,
        pre_pause_ms: 0,
    };
}

/// `rate` / `pitch_st` replace the mood when `Some`.
pub fn resolve(mood: &str, rate: Option<f64>, pitch_st: Option<f64>) -> Result<Prosody, String> {
    let mut prosody = from_mood(mood)?;
    if let Some(rate) = rate {
        if !rate.is_finite() || rate <= 0.0 {
            return Err("rate must be a finite number above 0".into());
        }
        prosody.rate = rate;
    }
    if let Some(pitch_st) = pitch_st {
        if !pitch_st.is_finite() {
            return Err("pitch-st must be finite".into());
        }
        prosody.pitch_st = pitch_st;
    }
    Ok(prosody)
}

fn from_mood(mood: &str) -> Result<Prosody, String> {
    if mood == "neutral" {
        return Ok(Prosody::NEUTRAL);
    }
    let caller = caller_point(mood)?;
    let (v, a, _) = respond(caller);
    let planned = plan(v, a);
    Ok(Prosody {
        mood: mood_word(mood)?,
        rate: planned.rate,
        pitch_st: planned.pitch_st,
        energy: planned.energy,
        pre_pause_ms: planned.pause_ms,
    })
}

fn mood_word(mood: &str) -> Result<&'static str, String> {
    Ok(match mood {
        "warm" => "warm",
        "calm" => "calm",
        "sad" => "sad",
        "tired" => "tired",
        "anxious" => "anxious",
        "angry" => "angry",
        "joy" => "joy",
        "excited" => "excited",
        other => {
            return Err(format!(
                "unknown mood {other:?}; use neutral, warm, calm, sad, tired, anxious, angry, joy, excited"
            ))
        }
    })
}

#[derive(Clone, Copy)]
struct Caller {
    v: f32,
    a: f32,
    d: f32,
}

/// One point inside each `label()` region. Not a measured emotion.
fn caller_point(mood: &str) -> Result<Option<Caller>, String> {
    let c = |v, a, d| Caller { v, a, d };
    Ok(Some(match mood {
        // `respond(None)` is the neutral-warm base. Calm's arm leaves that base in place.
        "warm" => return Ok(None),
        "calm" => c(0.0, 0.10, 0.50),
        "angry" => c(-0.6, 0.80, 0.75),
        "anxious" => c(-0.6, 0.80, 0.30),
        "sad" => c(-0.6, 0.45, 0.40),
        "tired" => c(-0.6, 0.20, 0.40),
        "joy" => c(0.80, 0.50, 0.55),
        "excited" => c(0.80, 0.80, 0.55),
        other => {
            return Err(format!(
                "unknown mood {other:?}; use neutral, warm, calm, sad, tired, anxious, angry, joy, excited"
            ))
        }
    }))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Affect {
    Neutral,
    Calm,
    Joy,
    Excited,
    Sad,
    Tired,
    Angry,
    Anxious,
}

/// `EmotionFrame::label`, confidence 1. The caller points above are built to hit these arms.
fn label(c: Caller) -> Affect {
    let (v, a, d) = (c.v, c.a, c.d);
    match (v, a) {
        (v, a) if v >= 0.25 && a >= 0.6 => Affect::Excited,
        (v, _) if v >= 0.25 => Affect::Joy,
        (v, a) if v <= -0.25 && a >= 0.6 && d >= 0.5 => Affect::Angry,
        (v, a) if v <= -0.25 && a >= 0.6 => Affect::Anxious,
        (v, a) if v <= -0.25 && a < 0.35 => Affect::Tired,
        (v, _) if v <= -0.25 => Affect::Sad,
        (_, a) if a < 0.25 => Affect::Calm,
        _ => Affect::Neutral,
    }
}

/// `StubExpressor::respond`. `None` is the no-caller base.
fn respond(caller: Option<Caller>) -> (f32, f32, f32) {
    let (mut v, mut a, mut d) = (0.3_f32, 0.35, 0.5);
    let Some(c) = caller else {
        return (v, a, d);
    };
    match label(c) {
        Affect::Angry => {
            a = 0.2;
            d = 0.35;
            v = 0.2;
        }
        Affect::Anxious => {
            a = 0.15;
            d = 0.55;
            v = 0.3;
        }
        Affect::Sad | Affect::Tired => {
            a = 0.2;
            v = 0.25;
            d = 0.45;
        }
        Affect::Joy | Affect::Excited => {
            v = (c.v * 0.9).max(0.3);
            a = (c.a * 0.85).max(0.35);
        }
        Affect::Calm | Affect::Neutral => {}
    }
    (v, a, d)
}

struct Planned {
    pitch_st: f64,
    rate: f64,
    energy: f64,
    pause_ms: u32,
}

/// `ProsodyExpressor::plan` then `ProsodyControl::clamped`.
fn plan(valence: f32, arousal: f32) -> Planned {
    let pitch = (2.0 * valence + 1.5 * (arousal - 0.35)).clamp(-4.0, 4.0);
    let rate = (0.9 + 0.25 * arousal).clamp(0.8, 1.2);
    let energy = (0.75 + 0.4 * arousal).clamp(0.6, 1.2);
    let pause = if arousal < 0.25 { 250 } else { 0 };
    Planned {
        pitch_st: f64::from(pitch),
        rate: f64::from(rate),
        energy: f64::from(energy),
        pause_ms: pause,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(got: f64, expect: f64) {
        assert!((got - expect).abs() < 1e-5, "{got} != {expect}");
    }

    #[test]
    fn neutral_is_the_resting_identity() {
        let p = resolve("neutral", None, None).unwrap();
        assert_eq!(p, Prosody::NEUTRAL);
    }

    #[test]
    fn flags_replace_the_mood_value() {
        let p = resolve("sad", Some(1.1), Some(-2.0)).unwrap();
        near(p.rate, 1.1);
        near(p.pitch_st, -2.0);
        assert_eq!(p.pre_pause_ms, 250);
    }

    #[test]
    fn sad_matches_the_expressor_arithmetic() {
        let p = resolve("sad", None, None).unwrap();
        near(p.pitch_st, 0.275);
        near(p.rate, 0.95);
        near(p.energy, 0.83);
        assert_eq!(p.pre_pause_ms, 250);
        let tired = resolve("tired", None, None).unwrap();
        near(tired.pitch_st, p.pitch_st);
        near(tired.rate, p.rate);
    }

    #[test]
    fn joy_uses_the_chosen_caller_point() {
        let p = resolve("joy", None, None).unwrap();
        near(p.pitch_st, 1.5525);
        near(p.rate, 1.00625);
        near(p.energy, 0.92);
        assert_eq!(p.pre_pause_ms, 0);
    }
}
