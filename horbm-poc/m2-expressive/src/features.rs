//! What one FARGAN frame actually is.
//!
//! FARGAN does not take a waveform. `fargan_synthesize` reads 20 floats
//! for every 10 ms of 16 kHz audio (160 samples). The writer in Opus is
//! `lpcnet_compute_single_frame_features` (`dnn/lpcnet_enc.c`,
//! `compute_frame_features`). `fargan_demo -features` stores only the first
//! `NB_FEATURES` (20) of the 36-float analysis vector. This crate does not
//! build that analysis front-end.

/// Floats in one FARGAN feature frame.
pub const NB_FEATURES: usize = 20;
/// Samples in one FARGAN frame at 16 kHz (10 ms).
pub const FRAME_SAMPLES: usize = 160;
/// Frames inside one duplex tick (80 ms).
pub const FRAMES_PER_CHUNK: usize = 8;
/// 16 kHz. FARGAN and the nonverbal mouth both use this rate.
pub const SAMPLE_RATE_HZ: u32 = 16_000;

/// Layout of the 20 floats, taken from `dnn/lpcnet_enc.c` in Opus
/// `ba1d664ca860a1154afa31081cd2a3f72fc8f2b1`.
///
/// * `[0..18]` — 18 Bark cepstra. `dct` of `log10` band energies, then
///   `features[0] -= 4`. Bands, window, and DCT are `dnn/freq.c`. This crate
///   does not compute them.
/// * `[18]` — pitch code from PitchDNN (`st->dnn_pitch`), not a raw lag.
///   The period in samples is
///   `floor(0.5 + 256 / 2^(feature + 1.5))`, clamped to 32..=256.
/// * `[19]` — voicing. Pitch correlation is squashed with
///   `log(1 + exp(5 * corr)) / log(1 + exp(5))`, then 0.5 is subtracted.
///   Strong voicing lands near +0.5, weak voicing near -0.5.
///
/// Features `[20..36]` in the full LPCNet vector are the 16 LPC coefficients.
/// FARGAN's demo does not write them, and `fargan_synthesize` does not read them.
pub const FEATURE_LAYOUT: &str = "18 Bark cepstra, pitch code, voicing code";

/// Pitch code for a period in samples at 16 kHz.
/// Inverse of the expression in `fargan_period` (`dnn/fargan.c`).
pub fn pitch_feature_from_period(period_samples: f32) -> f32 {
    let period = period_samples.clamp(32.0, 256.0);
    (256.0 / period).log2() - 1.5
}

/// Period in samples from a pitch code. Same expression as `fargan_period`,
/// before the 32..=256 clamp.
pub fn period_from_pitch_feature(feature: f32) -> i32 {
    (0.5 + 256.0 / 2.0_f32.powf(feature + 1.5)).floor() as i32
}

/// Voicing code from the correlation term in `compute_frame_features`.
/// `raw_corr` is the value before the `log(1+exp(5*x))` squash.
pub fn voicing_feature(raw_corr: f32) -> f32 {
    let frame_corr = (1.0 + (5.0 * raw_corr).exp()).ln() / (1.0 + 5.0_f32.exp()).ln();
    frame_corr - 0.5
}

/// A 20-float frame with a made-up cepstrum plus a real pitch code and
/// voicing code. The cepstrum is not LPCNet analysis. It exists so the
/// vocoder can be timed. It is not a claim about speech quality.
pub fn stand_in_voiced_frame(period_samples: f32, raw_corr: f32) -> [f32; NB_FEATURES] {
    let mut features = [0.0; NB_FEATURES];
    features[0] = 1.5;
    for (i, slot) in features.iter_mut().enumerate().take(18).skip(1) {
        *slot = 0.35 / i as f32;
    }
    features[18] = pitch_feature_from_period(period_samples);
    features[19] = voicing_feature(raw_corr);
    features
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitch_code_round_trips_near_80_samples() {
        let code = pitch_feature_from_period(80.0);
        let period = period_from_pitch_feature(code);
        assert!((period - 80).abs() <= 1, "period {period}");
    }

    #[test]
    fn voicing_of_a_strong_correlation_is_near_plus_half() {
        let code = voicing_feature(1.0);
        assert!(code > 0.4 && code < 0.51, "{code}");
    }
}
