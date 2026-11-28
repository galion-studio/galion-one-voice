//! One-thread FARGAN vocoder. The C code is Xiph Opus, BSD-3-Clause.
//! Weights are the official `fargan_sq1Ab_adv_50` tables fetched by `fetch.sh`.
//! SIMD is AVX2 inside that one thread. There is no second thread.

use crate::features::{FRAMES_PER_CHUNK, FRAME_SAMPLES, NB_FEATURES};

const CONT_SAMPLES: usize = 320;
const CONT_FRAMES: usize = 5;

enum Raw {}

extern "C" {
    fn m2_fargan_new() -> *mut Raw;
    fn m2_fargan_free(m: *mut Raw);
    fn m2_fargan_cont(m: *mut Raw, pcm320: *const f32, features5x20: *const f32) -> i32;
    fn m2_fargan_frame(m: *mut Raw, features20: *const f32, pcm160: *mut f32) -> i32;
}

/// A loaded FARGAN state. Create it at startup. `frame` is the 10 ms step.
pub struct Fargan {
    raw: *mut Raw,
    started: bool,
}

unsafe impl Send for Fargan {}

impl Drop for Fargan {
    fn drop(&mut self) {
        unsafe { m2_fargan_free(self.raw) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FarganError {
    /// Weights failed to load, or allocation failed.
    Init,
    /// `frame` was called before `start`.
    NotStarted,
}

impl Fargan {
    pub fn new() -> Result<Self, FarganError> {
        let raw = unsafe { m2_fargan_new() };
        if raw.is_null() {
            return Err(FarganError::Init);
        }
        Ok(Self {
            raw,
            started: false,
        })
    }

    /// Prime the pitch buffer. `pcm` is 20 ms (320 samples) at 16 kHz.
    /// `features` is five frames; the Opus demo repeats the first real frame
    /// five times when it has no history. Zeros are a valid `pcm`.
    pub fn start(
        &mut self,
        pcm: &[f32; CONT_SAMPLES],
        features: &[[f32; NB_FEATURES]; CONT_FRAMES],
    ) -> Result<(), FarganError> {
        let mut flat = [0.0; CONT_FRAMES * NB_FEATURES];
        for (i, frame) in features.iter().enumerate() {
            flat[i * NB_FEATURES..(i + 1) * NB_FEATURES].copy_from_slice(frame);
        }
        let rc = unsafe { m2_fargan_cont(self.raw, pcm.as_ptr(), flat.as_ptr()) };
        if rc != 0 {
            return Err(FarganError::Init);
        }
        self.started = true;
        Ok(())
    }

    /// Synthesize 10 ms (160 samples) from one 20-float feature frame.
    pub fn frame(
        &mut self,
        features: &[f32; NB_FEATURES],
    ) -> Result<[f32; FRAME_SAMPLES], FarganError> {
        if !self.started {
            return Err(FarganError::NotStarted);
        }
        let mut pcm = [0.0; FRAME_SAMPLES];
        let rc = unsafe { m2_fargan_frame(self.raw, features.as_ptr(), pcm.as_mut_ptr()) };
        if rc != 0 {
            return Err(FarganError::NotStarted);
        }
        Ok(pcm)
    }

    /// Eight frames, one 80 ms duplex chunk (1280 samples) at 16 kHz.
    pub fn chunk80(
        &mut self,
        features: &[[f32; NB_FEATURES]; FRAMES_PER_CHUNK],
    ) -> Result<[f32; FRAME_SAMPLES * FRAMES_PER_CHUNK], FarganError> {
        let mut out = [0.0; FRAME_SAMPLES * FRAMES_PER_CHUNK];
        for (i, frame) in features.iter().enumerate() {
            let pcm = self.frame(frame)?;
            let start = i * FRAME_SAMPLES;
            out[start..start + FRAME_SAMPLES].copy_from_slice(&pcm);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::stand_in_voiced_frame;

    fn started() -> Fargan {
        let mut f = Fargan::new().expect("weights");
        let frame = stand_in_voiced_frame(80.0, 0.85);
        let features = [frame; CONT_FRAMES];
        f.start(&[0.0; CONT_SAMPLES], &features).unwrap();
        f
    }

    #[test]
    fn frame_before_start_is_an_error() {
        let mut f = Fargan::new().expect("weights");
        let err = f.frame(&stand_in_voiced_frame(80.0, 0.8)).unwrap_err();
        assert_eq!(err, FarganError::NotStarted);
    }

    #[test]
    fn an_80ms_chunk_is_finite_and_not_silent() {
        let mut f = started();
        let frame = stand_in_voiced_frame(80.0, 0.9);
        let chunk = f.chunk80(&[frame; FRAMES_PER_CHUNK]).unwrap();
        assert!(chunk.iter().all(|s| s.is_finite()));
        let sum: f32 = chunk.iter().map(|s| s * s).sum();
        let rms = (sum / chunk.len() as f32).sqrt();
        assert!(rms > 1.0e-4, "rms {rms}");
    }
}
