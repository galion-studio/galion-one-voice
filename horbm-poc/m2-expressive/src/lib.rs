//! Expressive layer for the HORBM duplex loop.
//!
//! `nonverbal` is the backchannel mouth: breath, laugh, sigh, and mm-hm, as
//! 80 ms chunks at 16 kHz from one CHIMERA airway. `Fargan` is a one-thread
//! Xiph FARGAN vocoder.
//! Resampling between 16 kHz and 24 kHz goes through rubato.
//!
//! # FARGAN and a finished waveform
//!
//! FARGAN cannot take CHIMERA or Piper audio. Each 10 ms step wants the 20
//! floats documented in [`features`]: 18 Bark cepstra from the LPCNet
//! front-end, a PitchDNN pitch code, and a squashed voicing code. CHIMERA
//! already emits 16 kHz audio from a physical model. Piper (sherpa-onnx)
//! already emits neural speech, usually at 22050 Hz. Turning either into
//! those 20 floats and synthesizing again replaces the excitation. It is
//! not a smoother, and it does not keep the original speaker. This crate
//! does not include the LPCNet analysis front-end, so that path is not
//! measured. The bench times synthesis from a stand-in feature frame.

#[cfg(all(feature = "chimera", not(feature = "fallback-osc")))]
mod airway;
#[cfg(fargan_weights)]
pub mod fargan;
pub mod features;
pub mod nonverbal;
#[cfg(feature = "fallback-osc")]
mod osc;
pub mod resample;
mod score;

#[cfg(fargan_weights)]
pub use fargan::{Fargan, FarganError};
pub use features::{
    pitch_feature_from_period, stand_in_voiced_frame, voicing_feature, FEATURE_LAYOUT,
    FRAMES_PER_CHUNK, FRAME_SAMPLES, NB_FEATURES, SAMPLE_RATE_HZ,
};
pub use nonverbal::{nonverbal, Gesture};
pub use resample::{resample_16_to_24, resample_24_to_16, ResampleError};
pub use score::{gesture_score, AirPhase, Kind, Mood, ScoreFrame, CHUNK_SAMPLES};

/// True when this binary was built with the fetched FARGAN tables.
/// The live mouth does not run FARGAN: there is no LPCNet analysis front-end,
/// so the tables cannot revoice Piper or CHIMERA audio.
pub fn fargan_ready() -> bool {
    cfg!(fargan_weights)
}
