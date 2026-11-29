//! Frame energy and a decimated autocorrelation pitch.
//!
//! The production ear is `crates/horbm-ear` (YIN via `pitch-detection`).
//! This estimator is the stand-in: every 4th sample, shortest lag near the
//! best peak, so a pure tone lands on its fundamental. Speaking rate is a
//! constant 3 Hz while the frame is voiced. That keeps `pace_drop` false.
//! It is not the production speaking-rate tracker.

use crate::{FRAME_MS, FRAME_SAMPLES, SAMPLE_RATE};

/// Loud enough to be a vowel, quiet enough to ignore a nod played back
/// into a test. A full-scale sine of amplitude 400 has RMS ~283.
/// About 0.006 of full scale. The duplex barge no longer uses this cut.
/// `BargeEar` decides, after echo cancellation. This gate still marks a
/// frame for the contour.
pub(crate) const VOICE_RMS: f32 = 200.0;
/// While voiced. Above `eot.toml` `pace_min_hz` (1.5) and steady, so a
/// pace drop is not invented from the tone's zero crossings.
const SPEAKING_RATE_HZ: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cue {
    pub voiced: bool,
    pub f0_hz: f32,
    pub energy: f32,
    pub speaking_rate_hz: f32,
    pub pause_ms: u32,
}

/// Silence run, in frames, since the last voiced frame.
#[derive(Clone, Debug)]
pub struct Ear {
    silent_frames: u32,
}

impl Default for Ear {
    fn default() -> Self {
        Self::new()
    }
}

impl Ear {
    pub fn new() -> Self {
        Self { silent_frames: 0 }
    }

    pub fn reset(&mut self) {
        self.silent_frames = 0;
    }

    pub fn hear(&mut self, pcm: &[i16]) -> Cue {
        debug_assert_eq!(pcm.len(), FRAME_SAMPLES);
        let energy = rms(pcm);
        if energy >= VOICE_RMS {
            self.silent_frames = 0;
            Cue {
                voiced: true,
                f0_hz: f0_hz(pcm).unwrap_or(0.0),
                energy,
                speaking_rate_hz: SPEAKING_RATE_HZ,
                pause_ms: 0,
            }
        } else {
            self.silent_frames = self.silent_frames.saturating_add(1);
            Cue {
                voiced: false,
                f0_hz: 0.0,
                energy,
                speaking_rate_hz: 0.0,
                pause_ms: self.silent_frames.saturating_mul(FRAME_MS),
            }
        }
    }
}

fn rms(pcm: &[i16]) -> f32 {
    if pcm.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0f64;
    for sample in pcm {
        let v = f64::from(*sample);
        sum += v * v;
    }
    (sum / pcm.len() as f64).sqrt() as f32
}

/// Fundamental, Hz. `None` when the frame is not periodic.
/// Decimation by 4: 16 kHz → 4 kHz. Lags cover 70–400 Hz.
pub fn f0_hz(pcm: &[i16]) -> Option<f32> {
    const STEP: usize = 4;
    const RATE: f32 = SAMPLE_RATE as f32 / STEP as f32;
    let mut down = Vec::with_capacity(pcm.len() / STEP);
    let mut sum = 0.0f64;
    for sample in pcm.iter().step_by(STEP) {
        sum += f64::from(*sample);
        down.push(*sample);
    }
    let n = down.len();
    if n < 32 {
        return None;
    }
    let mean = sum / n as f64;
    let mut energy = 0.0f64;
    for sample in &down {
        let v = f64::from(*sample) - mean;
        energy += v * v;
    }
    if energy < 1.0 {
        return None;
    }
    let min_lag = (RATE / 400.0).ceil() as usize;
    let max_lag = ((RATE / 70.0).floor() as usize).min(n / 2);
    if min_lag >= max_lag {
        return None;
    }
    let mut corr = vec![0.0f64; max_lag + 1];
    let mut best = 0.0f64;
    let mut best_lag = 0usize;
    for lag in min_lag..=max_lag {
        let end = n - lag;
        let mut acc = 0.0f64;
        for i in 0..end {
            acc += (f64::from(down[i]) - mean) * (f64::from(down[i + lag]) - mean);
        }
        // Divide by the overlap so a shorter lag does not win on length.
        let norm = acc / end as f64;
        corr[lag] = norm;
        if norm > best {
            best = norm;
            best_lag = lag;
        }
    }
    let variance = energy / n as f64;
    if best_lag == 0 || best <= 0.0 || variance <= 0.0 || best / variance < 0.3 {
        return None;
    }
    // Integer multiples of the period all correlate. The fundamental is the
    // shortest local peak, not the global one.
    let mut chosen = best_lag;
    for lag in min_lag..=max_lag {
        let left = corr[lag - 1];
        let right = if lag == max_lag {
            f64::MIN
        } else {
            corr[lag + 1]
        };
        if corr[lag] > left && corr[lag] >= right && corr[lag] > 0.55 * best {
            chosen = lag;
            break;
        }
    }
    let refined = if chosen > min_lag && chosen < max_lag {
        let y0 = corr[chosen - 1];
        let y1 = corr[chosen];
        let y2 = corr[chosen + 1];
        let denom = y0 - 2.0 * y1 + y2;
        if denom.abs() > 1.0e-9 {
            let delta = (0.5 * (y0 - y2) / denom).clamp(-0.5, 0.5);
            chosen as f32 + delta as f32
        } else {
            chosen as f32
        }
    } else {
        chosen as f32
    };
    Some(RATE / refined)
}

/// Fill `frame` with a sine. `phase` is radians and is updated.
pub fn fill_tone(frame: &mut [i16], hz: f32, amp: i16, phase: &mut f32) {
    let step = 2.0 * std::f32::consts::PI * hz / SAMPLE_RATE as f32;
    let amp = f32::from(amp);
    for slot in frame.iter_mut() {
        let value = (*phase).sin() * amp;
        *slot = value
            .round()
            .clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
        *phase += step;
        if *phase > 2.0 * std::f32::consts::PI {
            *phase -= 2.0 * std::f32::consts::PI;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pure_tone_lands_near_its_fundamental() {
        for hz in [150.0f32, 200.0, 240.0] {
            let mut phase = 0.0f32;
            let mut frame = [0i16; FRAME_SAMPLES];
            fill_tone(&mut frame, hz, 6_000, &mut phase);
            let got = f0_hz(&frame).unwrap_or(0.0);
            assert!((got - hz).abs() < 6.0, "wanted {hz} Hz, estimated {got}");
        }
    }

    #[test]
    fn silence_is_unvoiced_and_the_pause_grows_by_one_frame() {
        let mut ear = Ear::new();
        let quiet = [0i16; FRAME_SAMPLES];
        let first = ear.hear(&quiet);
        assert!(!first.voiced);
        assert_eq!(first.pause_ms, FRAME_MS);
        let second = ear.hear(&quiet);
        assert_eq!(second.pause_ms, FRAME_MS * 2);
        let mut phase = 0.0f32;
        let mut loud = [0i16; FRAME_SAMPLES];
        fill_tone(&mut loud, 200.0, 6_000, &mut phase);
        let voiced = ear.hear(&loud);
        assert!(voiced.voiced);
        assert_eq!(voiced.pause_ms, 0);
        assert!((voiced.f0_hz - 200.0).abs() < 6.0, "{}", voiced.f0_hz);
    }
}
