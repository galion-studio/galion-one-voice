//! Backchannel mouth. Default build drives CHIMERA through gesture scores.
//! `--no-default-features --features fallback-osc` restores the noise/sine generator.

pub use crate::score::{gesture_score, AirPhase, Kind, Mood, ScoreFrame, CHUNK_SAMPLES};

/// One gesture, handed out 80 ms at a time.
pub struct Gesture {
    #[cfg(feature = "fallback-osc")]
    samples: Vec<f32>,
    #[cfg(feature = "fallback-osc")]
    pos: usize,
    #[cfg(all(feature = "chimera", not(feature = "fallback-osc")))]
    mouth: s1_chimera::ChimeraMouth,
    #[cfg(all(feature = "chimera", not(feature = "fallback-osc")))]
    frames: Vec<s1_chimera::BodyFrame>,
    #[cfg(all(feature = "chimera", not(feature = "fallback-osc")))]
    index: usize,
}

impl Gesture {
    #[cfg(feature = "fallback-osc")]
    pub(crate) fn from_samples(samples: Vec<f32>) -> Self {
        Self { samples, pos: 0 }
    }

    pub fn duration_samples(&self) -> usize {
        #[cfg(feature = "fallback-osc")]
        {
            self.samples.len()
        }
        #[cfg(all(feature = "chimera", not(feature = "fallback-osc")))]
        {
            self.frames.len() * CHUNK_SAMPLES
        }
    }

    /// Next 80 ms chunk at 16 kHz. The last oscillator chunk is zero-padded.
    /// A CHIMERA chunk is one `ChimeraMouth::render_frame`.
    pub fn next_chunk(&mut self) -> Option<[f32; CHUNK_SAMPLES]> {
        #[cfg(feature = "fallback-osc")]
        {
            if self.pos >= self.samples.len() {
                return None;
            }
            let mut chunk = [0.0; CHUNK_SAMPLES];
            let n = (self.samples.len() - self.pos).min(CHUNK_SAMPLES);
            chunk[..n].copy_from_slice(&self.samples[self.pos..self.pos + n]);
            self.pos += n;
            Some(chunk)
        }
        #[cfg(all(feature = "chimera", not(feature = "fallback-osc")))]
        {
            let frame = self.frames.get(self.index)?;
            let chunk = self.mouth.render_frame(frame);
            self.index += 1;
            Some(chunk)
        }
    }
}

/// Build one gesture. The duplex backchannel calls this, then [`Gesture::next_chunk`]
/// once per 80 ms tick. The default mouth is one shared CHIMERA body for the
/// whole gesture, so the tract moves across chunks instead of restarting.
pub fn nonverbal(kind: Kind, mood: Mood) -> Gesture {
    #[cfg(feature = "fallback-osc")]
    {
        crate::osc::osc_gesture(kind, mood)
    }
    #[cfg(all(feature = "chimera", not(feature = "fallback-osc")))]
    {
        let (mouth, frames) = crate::airway::prepare(kind, mood);
        Gesture {
            mouth,
            frames,
            index: 0,
        }
    }
}

#[cfg(all(feature = "chimera", not(feature = "fallback-osc")))]
#[cfg(test)]
mod tests {
    use super::*;

    fn rms(chunk: &[f32]) -> f32 {
        let sum: f32 = chunk.iter().map(|s| s * s).sum();
        (sum / chunk.len() as f32).sqrt()
    }

    #[test]
    fn each_kind_renders_finite_16k_chunks() {
        for kind in [Kind::Breath, Kind::Laugh, Kind::Sigh, Kind::MmHm] {
            let mut g = nonverbal(kind, Mood::new(0.45));
            let n = g.duration_samples() / CHUNK_SAMPLES;
            assert!(n >= 4, "{kind:?} {n}");
            let mut energy = 0.0;
            for _ in 0..n {
                let chunk = g.next_chunk().expect("frame");
                assert_eq!(chunk.len(), CHUNK_SAMPLES);
                assert!(chunk.iter().all(|s| s.is_finite()), "{kind:?}");
                energy += rms(&chunk);
            }
            assert!(g.next_chunk().is_none());
            assert!(energy > 0.0, "{kind:?}");
        }
    }
}

#[cfg(not(any(
    feature = "fallback-osc",
    all(feature = "chimera", not(feature = "fallback-osc"))
)))]
compile_error!("enable the default chimera feature, or fallback-osc");
