//! Gesture scores for the four backchannel tags.
//!
//! The tag names and the idea of a mood that changes the gesture come from
//! Flock Speech's Goldfinch. No Goldfinch code is copied. phonemizer and
//! espeak-ng are not used.
//!
//! Each frame is one 80 ms duplex tick. The numbers are knobs that shape the
//! score. They are not fitted to a recording.

/// Samples in one duplex tick. 80 ms at 16 kHz.
pub const CHUNK_SAMPLES: usize = 1280;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// `[breath]`: inhale, then exhale, glottis open.
    Breath,
    /// `[laugh]`: pulsed lung pressure, high intended F0, aspiration.
    Laugh,
    /// `[sigh]`: falling intended F0, then a breathy release.
    Sigh,
    /// Nasal hum: closed lips, open velum, F0 up then down.
    MmHm,
}

/// Mood scales the scores. `energy` is 0..1. `valence` is -1..1.
/// Values outside those ranges are clamped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mood {
    pub energy: f32,
    pub valence: f32,
}

impl Mood {
    pub fn new(energy: f32) -> Self {
        Self {
            energy: energy.clamp(0.0, 1.0),
            valence: 0.0,
        }
    }

    pub fn with_valence(self, valence: f32) -> Self {
        Self {
            valence: valence.clamp(-1.0, 1.0),
            ..self
        }
    }
}

/// What the airway is doing for one 80 ms tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AirPhase {
    Inhale,
    Exhale,
    Speech,
    Rest,
}

/// One tick of the gesture. `f0_hz` is the contour.
/// `s1_chimera::BodyFrame.f0_hz` writes it to `VoiceSource::f0`. Zero keeps
/// the male default, 110 Hz, which is what an unvoiced breath asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScoreFrame {
    /// Relative lung drive, 0..about 1.2. Speech uses it as pressure.
    /// Inhale and exhale use it as |flow|.
    pub lung_pressure: f32,
    /// 0 open glottis, 1 pressed.
    pub glottal_adduction: f32,
    /// Intended fundamental, Hz.
    pub f0_hz: f32,
    /// 0..1, CHIMERA breathiness.
    pub aspiration: f32,
    pub lip_closed: bool,
    /// 0 shut, 1 nasal.
    pub velum_open: f32,
    /// 0 closed jaw, 1 open. Ignored when the lips are closed.
    pub openness: f32,
    pub phase: AirPhase,
}

pub fn gesture_score(kind: Kind, mood: Mood) -> Vec<ScoreFrame> {
    let energy = mood.energy.clamp(0.0, 1.0);
    let valence = mood.valence.clamp(-1.0, 1.0);
    match kind {
        Kind::Breath => breath(energy, valence),
        Kind::Laugh => laugh(energy, valence),
        Kind::Sigh => sigh(energy, valence),
        Kind::MmHm => mm_hm(energy, valence),
    }
}

fn breath(energy: f32, valence: f32) -> Vec<ScoreFrame> {
    let drive = 0.55 + 0.40 * energy;
    let open = (0.55 + 0.1 * valence).clamp(0.3, 0.9);
    let mut frames = Vec::with_capacity(4);
    for phase in [
        AirPhase::Inhale,
        AirPhase::Inhale,
        AirPhase::Exhale,
        AirPhase::Exhale,
    ] {
        frames.push(ScoreFrame {
            lung_pressure: drive,
            glottal_adduction: 0.05,
            f0_hz: 0.0,
            aspiration: 0.85 + 0.12 * energy,
            lip_closed: false,
            velum_open: 0.05,
            openness: open,
            phase,
        });
    }
    frames
}

fn laugh(energy: f32, valence: f32) -> Vec<ScoreFrame> {
    let pulses = 4 + (energy * 2.0) as usize;
    let high = 0.75 + 0.40 * energy + 0.12 * valence.max(0.0);
    let low = 0.28 + 0.08 * energy;
    let f0 = 190.0 + 70.0 * energy + 35.0 * valence;
    let mut frames = Vec::with_capacity(pulses * 2);
    for i in 0..pulses {
        let burst = i % 2 == 0;
        frames.push(ha(
            if burst { high } else { low },
            f0 + if burst { 8.0 } else { -12.0 },
            energy,
        ));
        frames.push(ha(low * 0.85, f0 - 18.0, energy));
    }
    frames
}

fn ha(pressure: f32, f0: f32, energy: f32) -> ScoreFrame {
    ScoreFrame {
        lung_pressure: pressure,
        glottal_adduction: 0.42,
        f0_hz: f0,
        aspiration: 0.50 + 0.35 * energy,
        lip_closed: false,
        velum_open: 0.08,
        openness: 0.72,
        phase: AirPhase::Speech,
    }
}

fn sigh(energy: f32, valence: f32) -> Vec<ScoreFrame> {
    let start_f0 = 155.0 + 20.0 * energy + 12.0 * valence;
    let drop = (0.28 + 0.10 * energy - 0.12 * valence).clamp(0.12, 0.55);
    let end_f0 = start_f0 * (1.0 - drop);
    let mut frames = Vec::with_capacity(7);
    for i in 0..5 {
        let t = i as f32 / 4.0;
        frames.push(ScoreFrame {
            lung_pressure: lerp(0.72 + 0.25 * energy, 0.32, t),
            glottal_adduction: lerp(0.55, 0.18, t),
            f0_hz: lerp(start_f0, end_f0, t),
            aspiration: lerp(0.30, 0.88, t),
            lip_closed: false,
            velum_open: 0.06,
            openness: lerp(0.45, 0.62, t),
            phase: AirPhase::Speech,
        });
    }
    for _ in 0..2 {
        frames.push(ScoreFrame {
            lung_pressure: 0.40 + 0.15 * energy,
            glottal_adduction: 0.05,
            f0_hz: end_f0,
            aspiration: 0.95,
            lip_closed: false,
            velum_open: 0.06,
            openness: 0.66,
            phase: AirPhase::Exhale,
        });
    }
    frames
}

fn mm_hm(energy: f32, valence: f32) -> Vec<ScoreFrame> {
    let base = 108.0 + 14.0 * energy;
    let rise = 22.0 + 18.0 * energy + 16.0 * valence.max(0.0) - 12.0 * (-valence).max(0.0);
    let peak = base + rise;
    let contour = [
        base,
        peak,
        base + rise * 0.35,
        peak * 0.92,
        base + rise * 0.2,
    ];
    let pressure = 0.50 + 0.35 * energy;
    contour
        .into_iter()
        .enumerate()
        .map(|(i, f0)| ScoreFrame {
            lung_pressure: if i == 2 { pressure * 0.45 } else { pressure },
            glottal_adduction: 0.62,
            f0_hz: f0,
            aspiration: 0.08 + 0.04 * energy,
            lip_closed: true,
            velum_open: 1.0,
            openness: 0.2,
            phase: AirPhase::Speech,
        })
        .collect()
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breath_is_an_open_glottis_inhale_then_exhale() {
        let score = gesture_score(Kind::Breath, Mood::new(0.5));
        assert!(score.iter().take(2).all(|f| f.phase == AirPhase::Inhale));
        assert!(score.iter().skip(2).all(|f| f.phase == AirPhase::Exhale));
        assert!(score
            .iter()
            .all(|f| f.glottal_adduction < 0.2 && f.aspiration > 0.8));
        assert!(score.iter().all(|f| !f.lip_closed && f.velum_open < 0.2));
    }

    #[test]
    fn laugh_pulses_the_lungs_and_sits_high() {
        let score = gesture_score(Kind::Laugh, Mood::new(0.5));
        assert!(score.len() >= 8);
        assert!(score
            .iter()
            .all(|f| f.phase == AirPhase::Speech && f.aspiration > 0.5));
        let high = score[0].lung_pressure;
        let low = score[1].lung_pressure;
        assert!(high > low + 0.2, "{high} vs {low}");
        assert!(score.iter().all(|f| f.f0_hz > 160.0));
    }

    #[test]
    fn sigh_f0_falls_then_the_glottis_opens() {
        let score = gesture_score(Kind::Sigh, Mood::new(0.4).with_valence(-0.2));
        let speech: Vec<_> = score
            .iter()
            .filter(|f| f.phase == AirPhase::Speech)
            .collect();
        assert!(speech.len() >= 3);
        assert!(speech.last().unwrap().f0_hz < speech[0].f0_hz);
        assert!(speech.last().unwrap().aspiration > speech[0].aspiration);
        assert!(score.last().unwrap().phase == AirPhase::Exhale);
        assert!(score.last().unwrap().glottal_adduction < 0.15);
    }

    #[test]
    fn mm_hm_is_a_nasal_hum_with_a_rise_and_fall() {
        let score = gesture_score(Kind::MmHm, Mood::new(0.5).with_valence(0.4));
        assert!(score.iter().all(|f| f.lip_closed && f.velum_open > 0.9));
        assert!(score[1].f0_hz > score[0].f0_hz);
        assert!(score[1].f0_hz > score[4].f0_hz);
        assert!(score[2].lung_pressure < score[0].lung_pressure);
    }

    #[test]
    fn energy_and_valence_scale_the_laugh() {
        let quiet = gesture_score(Kind::Laugh, Mood::new(0.05));
        let loud = gesture_score(Kind::Laugh, Mood::new(0.95));
        assert!(loud[0].lung_pressure > quiet[0].lung_pressure);
        assert!(loud.len() > quiet.len());
        let down = gesture_score(Kind::Laugh, Mood::new(0.5).with_valence(-1.0));
        let up = gesture_score(Kind::Laugh, Mood::new(0.5).with_valence(1.0));
        assert!(up[0].f0_hz > down[0].f0_hz + 20.0);
    }
}
