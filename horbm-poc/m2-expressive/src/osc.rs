//! Noise and sine gestures. Built only with `--no-default-features --features fallback-osc`.
//! The default mouth is the CHIMERA airway.

use crate::features::SAMPLE_RATE_HZ;
use crate::nonverbal::Gesture;
use crate::score::{Kind, Mood};

const SR: f32 = SAMPLE_RATE_HZ as f32;
const FADE: usize = 80;

pub fn osc_gesture(kind: Kind, mood: Mood) -> Gesture {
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
    Gesture::from_samples(samples)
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
    use crate::score::CHUNK_SAMPLES;

    fn rms(samples: &[f32]) -> f32 {
        let sum: f32 = samples.iter().map(|s| s * s).sum();
        (sum / samples.len() as f32).sqrt()
    }

    fn all(kind: Kind, mood: Mood) -> Vec<f32> {
        let mut gesture = osc_gesture(kind, mood);
        let mut out = Vec::new();
        while let Some(chunk) = gesture.next_chunk() {
            out.extend_from_slice(&chunk);
        }
        out
    }

    #[test]
    fn each_kind_is_finite_16k_chunks() {
        for kind in [Kind::Breath, Kind::Laugh, Kind::Sigh, Kind::MmHm] {
            let g = osc_gesture(kind, Mood::new(0.4));
            assert!(g.duration_samples() > CHUNK_SAMPLES / 2, "{kind:?}");
            let audio = all(kind, Mood::new(0.4));
            assert!(audio.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
            assert!(rms(&audio) > 0.01, "{kind:?}");
        }
    }

    #[test]
    fn a_louder_laugh_is_louder() {
        let quiet = all(Kind::Laugh, Mood::new(0.05));
        let loud = all(Kind::Laugh, Mood::new(0.95));
        assert!(rms(&loud) > rms(&quiet));
    }
}
