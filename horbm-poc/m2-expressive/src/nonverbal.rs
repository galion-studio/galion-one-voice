//! Breaths, laughs, sighs, and mm-hm as 80 ms chunks at 16 kHz.
//!
//! Goldfinch (flockspeech) is the research pick for these sounds. Its code
//! and voice weights are Apache-2.0, and the bundled Vocos weights are MIT.
//! The text path also installs phonemizer and espeak-ng, which are GPL-3.0.
//! Goldfinch is a 24 kHz sentence model, not an 80 ms chunk mouth. This
//! module does not link it. The sounds here are a small original synthesizer:
//! noise, sines, and a one-pole lowpass. There are no weights.

use crate::features::SAMPLE_RATE_HZ;

/// Samples in one duplex tick. 80 ms at 16 kHz.
pub const CHUNK_SAMPLES: usize = 1280;

const SR: f32 = SAMPLE_RATE_HZ as f32;
const FADE: usize = 80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Breath,
    Laugh,
    Sigh,
    MmHm,
}

/// 0 is quiet, 1 is energetic. Values outside that range are clamped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mood {
    pub energy: f32,
}

impl Mood {
    pub fn new(energy: f32) -> Self {
        Self {
            energy: energy.clamp(0.0, 1.0),
        }
    }
}

/// One gesture, already rendered, handed out 80 ms at a time.
/// The last chunk is zero-padded to [`CHUNK_SAMPLES`].
pub struct Gesture {
    samples: Vec<f32>,
    pos: usize,
}

impl Gesture {
    pub fn duration_samples(&self) -> usize {
        self.samples.len()
    }

    pub fn as_slice(&self) -> &[f32] {
        &self.samples
    }

    pub fn next_chunk(&mut self) -> Option<[f32; CHUNK_SAMPLES]> {
        if self.pos >= self.samples.len() {
            return None;
        }
        let mut chunk = [0.0; CHUNK_SAMPLES];
        let n = (self.samples.len() - self.pos).min(CHUNK_SAMPLES);
        chunk[..n].copy_from_slice(&self.samples[self.pos..self.pos + n]);
        self.pos += n;
        Some(chunk)
    }

    pub fn chunks(&self) -> Vec<[f32; CHUNK_SAMPLES]> {
        let mut copy = Gesture {
            samples: self.samples.clone(),
            pos: 0,
        };
        let mut out = Vec::new();
        while let Some(chunk) = copy.next_chunk() {
            out.push(chunk);
        }
        out
    }
}

/// Render one nonverbal gesture. The duplex backchannel calls this and then
/// pulls [`Gesture::next_chunk`] once per 80 ms tick.
pub fn nonverbal(kind: Kind, mood: Mood) -> Gesture {
    let energy = mood.energy.clamp(0.0, 1.0);
    let mut samples = match kind {
        Kind::Breath => breath(energy),
        Kind::Laugh => laugh(energy),
        Kind::Sigh => sigh(energy),
        Kind::MmHm => mm_hm(energy),
    };
    fade(&mut samples);
    for s in &mut samples {
        *s = s.clamp(-1.0, 1.0);
    }
    Gesture { samples, pos: 0 }
}

struct Rng(u32);

impl Rng {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        if x == 0 {
            x = 0xA5A5_A5A5;
        }
        self.0 = x;
        (x as f32) / (u32::MAX as f32) * 2.0 - 1.0
    }
}

fn pole_a(cutoff_hz: f32) -> f32 {
    1.0 - (-std::f32::consts::TAU * cutoff_hz / SR).exp()
}

fn attack_decay(i: usize, n: usize, attack: f32) -> f32 {
    if n == 0 {
        return 0.0;
    }
    let t = i as f32 / n as f32;
    if t < attack {
        t / attack
    } else {
        ((1.0 - t) / (1.0 - attack)).max(0.0)
    }
}

fn fade(samples: &mut [f32]) {
    let n = samples.len().min(FADE);
    for i in 0..n {
        let g = i as f32 / n as f32;
        samples[i] *= g;
        let j = samples.len() - 1 - i;
        samples[j] *= g;
    }
}

fn breath(energy: f32) -> Vec<f32> {
    let dur = 0.30 - 0.12 * energy;
    let n = (dur * SR) as usize;
    let gain = 0.08 + 0.20 * energy;
    let a = pole_a(450.0 + 800.0 * energy);
    let mut rng = Rng(0x00B2_EA71);
    let mut y = 0.0;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        y += a * (rng.next() - y);
        out.push(y * attack_decay(i, n, 0.25) * gain);
    }
    out
}

fn sigh(energy: f32) -> Vec<f32> {
    let dur = 0.72 - 0.16 * energy;
    let n = (dur * SR) as usize;
    let gain = 0.07 + 0.14 * energy;
    let mut rng = Rng(0x0516_0001);
    let mut y = 0.0;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / n as f32;
        let cutoff = 1400.0 + (280.0 - 1400.0) * t;
        let a = pole_a(cutoff);
        y += a * (rng.next() - y);
        let env = attack_decay(i, n, 0.18);
        out.push(y * env * gain);
    }
    out
}

fn laugh(energy: f32) -> Vec<f32> {
    let pulses = 4 + (energy * 3.0) as usize;
    let gap = ((0.046 - 0.018 * energy) * SR) as usize;
    let pulse_len = ((0.075 - 0.02 * energy) * SR) as usize;
    let f0 = 155.0 + 70.0 * energy;
    let gain = 0.16 + 0.34 * energy;
    let mut rng = Rng(0x1A06_BEEF);
    let mut out = Vec::new();
    let na = pole_a(1600.0 + 600.0 * energy);
    let mut ny = 0.0;
    let mut phase = 0.0;
    for p in 0..pulses {
        for i in 0..pulse_len {
            let t = i as f32 / SR;
            phase += f0 / SR;
            let env = (-t * (26.0 + 12.0 * energy)).exp();
            ny += na * (rng.next() - ny);
            let w = phase * std::f32::consts::TAU;
            let voiced = 0.62 * w.sin() + 0.22 * (2.0 * w).sin();
            out.push(gain * env * (voiced + 0.16 * ny));
        }
        if p + 1 != pulses {
            out.extend(std::iter::repeat(0.0).take(gap));
        }
    }
    out
}

fn mm_hm(energy: f32) -> Vec<f32> {
    let f1 = 112.0 + 28.0 * energy;
    let f2 = f1 * (1.05 + 0.05 * energy);
    let gain = 0.12 + 0.26 * energy;
    let mut out = Vec::new();
    hum(&mut out, f1, 0.14, gain, 650.0);
    out.extend(std::iter::repeat(0.0).take((0.05 * SR) as usize));
    hum(&mut out, f2, 0.18, gain * 1.1, 900.0);
    out
}

fn hum(out: &mut Vec<f32>, f0: f32, secs: f32, gain: f32, cutoff: f32) {
    let n = (secs * SR) as usize;
    let a = pole_a(cutoff);
    let mut y = 0.0;
    let mut phase = 0.0;
    for i in 0..n {
        phase += f0 / SR;
        let w = phase * std::f32::consts::TAU;
        let s = w.sin() + 0.28 * (2.0 * w).sin() + 0.08 * (3.0 * w).sin();
        y += a * (s - y);
        out.push(y * attack_decay(i, n, 0.22) * gain);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(samples: &[f32]) -> f32 {
        let sum: f32 = samples.iter().map(|s| s * s).sum();
        (sum / samples.len() as f32).sqrt()
    }

    #[test]
    fn each_kind_is_finite_16k_chunks() {
        for kind in [Kind::Breath, Kind::Laugh, Kind::Sigh, Kind::MmHm] {
            let g = nonverbal(kind, Mood::new(0.4));
            assert!(g.duration_samples() > CHUNK_SAMPLES / 2, "{kind:?}");
            let chunks = g.chunks();
            assert!(!chunks.is_empty());
            for chunk in &chunks {
                assert!(chunk.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            }
            assert!(rms(g.as_slice()) > 0.01, "{kind:?}");
        }
    }

    #[test]
    fn a_louder_laugh_is_louder() {
        let quiet = nonverbal(Kind::Laugh, Mood::new(0.05));
        let loud = nonverbal(Kind::Laugh, Mood::new(0.95));
        assert!(rms(loud.as_slice()) > rms(quiet.as_slice()));
    }

    #[test]
    fn the_same_call_is_deterministic() {
        let a = nonverbal(Kind::MmHm, Mood::new(0.3));
        let b = nonverbal(Kind::MmHm, Mood::new(0.3));
        assert_eq!(a.as_slice(), b.as_slice());
    }

    #[test]
    fn chunks_cover_the_gesture_without_a_short_tail() {
        let g = nonverbal(Kind::Sigh, Mood::new(0.2));
        let mut pulled = 0;
        let mut cursor = nonverbal(Kind::Sigh, Mood::new(0.2));
        while cursor.next_chunk().is_some() {
            pulled += 1;
        }
        assert_eq!(pulled, g.chunks().len());
        assert!(cursor.next_chunk().is_none());
    }
}
