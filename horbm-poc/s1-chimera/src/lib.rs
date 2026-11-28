//! 80 ms body driver over [CHIMERA](https://github.com/jamesondh/chimera-vocal-synth).
//!
//! The airway, glottis, and articulators are CHIMERA's, MIT, Jameson Hodge, commit
//! [`CHIMERA_REV`]. This crate only maps one HORBM breath frame onto that engine and
//! pulls one chunk of audio.
//!
//! CHIMERA: `HumanVoice::render` advances in fixed 128-sample sub-blocks and applies
//! `set_source`, `set_articulation`, and `set_gate` at the start of the next `render`
//! (`docs/rust-engine.md`). Steady-state `render` is documented there as allocating
//! nothing. This driver does not schedule a gestural score on the audio path.

#![forbid(unsafe_code)]

mod map;
mod scenes;

pub use map::{
    map_frame, tension_from_open_quotient, BodyFrame, Mapped, Phase, Posture, Vowel,
    AIR_FLOW_FLOOR, EXHALE_SCALE, INHALE_SCALE, NASAL_PORT_CM2, VOWEL_PRESSURE_CM,
};
pub use scenes::{scenes, Scene};

/// Symphony clock. Same 80 ms as `horbm_breath::FRAME_MS`.
pub const FRAME_MS: u32 = 80;
/// Duplex rate. Same 16 kHz as `horbm_breath::SAMPLE_RATE`.
pub const SAMPLE_RATE: u32 = 16_000;
/// Samples in one returned chunk. 80 ms at 16 kHz.
pub const FRAME_SAMPLES: usize = 1_280;

/// CHIMERA commit this crate is pinned to.
pub const CHIMERA_REV: &str = "68b4bc7b68c33a458ec784f3f58a76672f1c7a19";
pub const CHIMERA_REPO: &str = "https://github.com/jamesondh/chimera-vocal-synth";

const _: () = assert!(FRAME_SAMPLES == SAMPLE_RATE as usize * FRAME_MS as usize / 1000);

/// One CHIMERA human voice, fed one [`BodyFrame`] at a time.
pub struct ChimeraMouth {
    voice: chimera::voice::human_voice::HumanVoice,
    /// `output_gain` at construction. Volume multiplies this. It is not compounded.
    base_gain: f64,
}

impl ChimeraMouth {
    /// Male body, output at [`SAMPLE_RATE`], oversample from [`oversample_for`].
    ///
    /// Parses CHIMERA's vowel and consonant tables here, so a later [`Self::render_frame`]
    /// does not initialise them.
    #[must_use]
    pub fn new() -> Self {
        chimera::phonetics::planner::init();
        let voice = chimera::voice::human_voice::HumanVoice::with_defaults(f64::from(SAMPLE_RATE));
        let base_gain = voice.output_gain;
        Self { voice, base_gain }
    }

    /// Internal-rate multiplier. At 16 kHz this is 4, so the airway runs at 64 kHz.
    ///
    /// CHIMERA's `oversample_for` is the smallest factor that keeps the simulation above
    /// 60 kHz. Below that the tubes go unstable (`human_voice.rs`).
    #[must_use]
    pub fn oversample(&self) -> usize {
        self.voice.m
    }

    /// Map `frame` onto the lungs, folds, tongue, lips, jaw, and velum, then render 80 ms.
    #[must_use]
    pub fn render_frame(&mut self, frame: &BodyFrame) -> [f32; FRAME_SAMPLES] {
        let mapped = map_frame(frame);
        self.voice.output_gain = self.base_gain * mapped.gain;
        self.voice
            .set_articulation(&mapped.artic, Some(mapped.tip_free));
        self.voice.set_source(&mapped.source);
        self.voice.set_gate(mapped.gate);
        let mut out = [0.0f32; FRAME_SAMPLES];
        self.voice.render(&mut out);
        out
    }
}

impl Default for ChimeraMouth {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chunk_matches_the_symphony_clock() {
        assert_eq!(FRAME_MS, 80);
        assert_eq!(SAMPLE_RATE, 16_000);
        assert_eq!(FRAME_SAMPLES, 1_280);
        assert_eq!(
            chimera::voice::human_voice::oversample_for(f64::from(SAMPLE_RATE)),
            4
        );
    }

    #[test]
    fn a_held_vowel_renders_finite_samples() {
        let mut mouth = ChimeraMouth::new();
        assert_eq!(mouth.oversample(), 4);
        let frame = scenes::held_vowel(Vowel::OpenA);
        let mut last = [0.0f32; FRAME_SAMPLES];
        for _ in 0..6 {
            last = mouth.render_frame(&frame);
        }
        assert!(
            last.iter().all(|s| s.is_finite()),
            "non-finite sample in the vowel chunk"
        );
        let energy: f64 = last.iter().map(|s| f64::from(*s) * f64::from(*s)).sum();
        assert!(
            energy > 0.0,
            "six frames of /ɑ/ produced silence; energy {energy}"
        );
    }

    #[test]
    fn a_higher_volume_is_a_louder_chunk_and_f0_is_accepted() {
        let mut quiet_mouth = ChimeraMouth::new();
        let mut loud_mouth = ChimeraMouth::new();
        let mut frame = scenes::held_vowel(Vowel::OpenA);
        frame.f0_hz = 140.0;
        let mut quiet = [0.0f32; FRAME_SAMPLES];
        let mut loud = [0.0f32; FRAME_SAMPLES];
        for _ in 0..6 {
            frame.volume = 0.2;
            quiet = quiet_mouth.render_frame(&frame);
            frame.volume = 1.0;
            loud = loud_mouth.render_frame(&frame);
        }
        let quiet_e: f64 = quiet.iter().map(|s| f64::from(*s) * f64::from(*s)).sum();
        let loud_e: f64 = loud.iter().map(|s| f64::from(*s) * f64::from(*s)).sum();
        assert!(quiet.iter().all(|s| s.is_finite()));
        assert!(loud.iter().all(|s| s.is_finite()));
        assert!(
            loud_e > quiet_e * 4.0,
            "volume 1 energy {loud_e} should be well above volume 0.2 energy {quiet_e}"
        );
    }
}
