//! Mouth plug. S1 renders a CHIMERA body frame. S2 fills `text` from
//! incremental articulation. This crate ships a stub so the loop runs now.
//!
//! One call is one 80 ms chunk (1 280 samples, 16 kHz, mono s16).

use crate::{FRAME_SAMPLES, SAMPLE_RATE};

/// Speech is the answer. A backchannel is a nod and must not move the
/// speech articulator: S2 keeps its incremental state across a nod.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChunkKind {
    Speech,
    Backchannel,
}

/// What the loop asks the mouth to render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpeakChunk<'a> {
    pub text: &'a str,
    /// `0` starts an utterance. The next call for that utterance is `1`.
    /// A backchannel uses `0` and does not consume the speech index.
    pub index: u32,
    pub kind: ChunkKind,
}

/// One rendered chunk. Silence is all zeros.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MouthChunk {
    pub pcm: [i16; FRAME_SAMPLES],
}

impl MouthChunk {
    pub fn silence() -> Self {
        Self {
            pcm: [0; FRAME_SAMPLES],
        }
    }

    pub fn audible(&self) -> bool {
        self.pcm.iter().any(|sample| *sample != 0)
    }

    pub fn peak(&self) -> i16 {
        self.pcm
            .iter()
            .map(|sample| sample.saturating_abs())
            .max()
            .unwrap_or(0)
    }
}

/// S1 implements this for CHIMERA. S2 implements the text side.
///
/// [`Mouth::cancel`] drops incremental speech state. The next speech chunk
/// with `index == 0` starts clean. A backchannel chunk must not count as
/// that reset and must not advance the speech index.
pub trait Mouth {
    fn speak_chunk(&mut self, chunk: SpeakChunk<'_>) -> MouthChunk;
    fn cancel(&mut self);
}

/// Tone mouth. Speech is a windowed 180 Hz tone. A nod uses the same
/// generator as `horbm-voice` `backchannel.rs` (`render`), peak under 110.
#[derive(Debug, Default)]
pub struct StubMouth {
    cancels: u32,
}

impl StubMouth {
    pub fn new() -> Self {
        Self { cancels: 0 }
    }

    pub fn cancels(&self) -> u32 {
        self.cancels
    }
}

impl Mouth for StubMouth {
    fn speak_chunk(&mut self, chunk: SpeakChunk<'_>) -> MouthChunk {
        if chunk.text.trim().is_empty() {
            return MouthChunk::silence();
        }
        if chunk.kind == ChunkKind::Backchannel {
            let pcm = crate::backchannel::render_nod(chunk.text, FRAME_SAMPLES, SAMPLE_RATE);
            return MouthChunk { pcm };
        }
        let mut pcm = [0i16; FRAME_SAMPLES];
        let peak = 4_000.0f32;
        let hz = 180.0f32;
        let rate = SAMPLE_RATE as f32;
        for (index, sample) in pcm.iter_mut().enumerate() {
            let t = index as f32 / FRAME_SAMPLES as f32;
            let window = 0.5 - 0.5 * (2.0 * std::f32::consts::PI * t).cos();
            let phase = 2.0 * std::f32::consts::PI * hz * (index as f32) / rate;
            *sample = (peak * window * phase.sin()).round() as i16;
        }
        MouthChunk { pcm }
    }

    fn cancel(&mut self) {
        self.cancels = self.cancels.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_is_loud_and_a_nod_stays_under_ordinary_speech() {
        let mut mouth = StubMouth::new();
        let speech = mouth.speak_chunk(SpeakChunk {
            text: "The kettle",
            index: 0,
            kind: ChunkKind::Speech,
        });
        assert!(speech.peak() > 200, "peak {}", speech.peak());
        let nod = mouth.speak_chunk(SpeakChunk {
            text: "mm-hm",
            index: 0,
            kind: ChunkKind::Backchannel,
        });
        assert!(nod.audible());
        assert!(nod.peak() <= 110, "nod peak {}", nod.peak());
        assert_eq!(mouth.cancels(), 0);
        mouth.cancel();
        assert_eq!(mouth.cancels(), 1);
    }
}
