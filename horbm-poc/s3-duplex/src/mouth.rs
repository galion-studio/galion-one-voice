//! Mouth plug. One call is one 80 ms chunk (1 280 samples, 16 kHz, mono s16).
//!
//! [`Mouth`] is the seam:
//! - `horbm-poc/m1-mouth` speaks Matcha (`--mouth matcha`, the default) or Piper
//! - `horbm-poc/m2-expressive` plays [`ChunkKind::Backchannel`]
//! - CHIMERA is `--mouth chimera`
//! - the tone stub is `--mouth stub` or `--stub-mouth`

use crate::color::SpeechColor;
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
    /// False once the open utterance has no more samples.
    /// The stub stays true; the duplex frame budget ends it.
    fn speaking(&self) -> bool {
        true
    }

    /// How many [`Mouth::speak_chunk`] calls have run. The measure uses this
    /// to time ticks that actually rendered.
    fn renders(&self) -> u64 {
        0
    }

    /// Name written on each reply in the JSONL log.
    fn name(&self) -> &str {
        "stub"
    }

    /// Wall time from the speech request to the first audible samples.
    /// `None` until those samples exist. Not a benchmark by itself.
    fn first_audio_ms(&self) -> Option<u64> {
        None
    }

    /// Another frame of an utterance whose stored guess frame was still
    /// silent. `None` means the loop plays the stored frame.
    fn pull_open(&mut self) -> Option<MouthChunk> {
        None
    }

    /// Next frame of a nod already started. `None` when the gesture is done.
    fn pull_nod(&mut self) -> Option<MouthChunk> {
        None
    }

    /// Drop a nod that has not finished. Speech is left alone.
    fn end_nod(&mut self) {}

    /// Rate, energy, pitch, and pause for the next speech chunk.
    /// Piper uses the rate as speed. CHIMERA uses all four. Neutral is a no-op
    /// on the numbers (speed 1, pitch 0).
    fn set_speech_color(&mut self, _color: SpeechColor) {}

    /// Listener feeling for the next breath, laugh, sigh, or mm-hm.
    fn set_listen_affect(&mut self, _valence: f32, _arousal: f32) {}
}

impl Mouth for Box<dyn Mouth> {
    fn speak_chunk(&mut self, chunk: SpeakChunk<'_>) -> MouthChunk {
        (**self).speak_chunk(chunk)
    }

    fn cancel(&mut self) {
        (**self).cancel();
    }

    fn speaking(&self) -> bool {
        (**self).speaking()
    }

    fn renders(&self) -> u64 {
        (**self).renders()
    }

    fn name(&self) -> &str {
        (**self).name()
    }

    fn first_audio_ms(&self) -> Option<u64> {
        (**self).first_audio_ms()
    }

    fn pull_open(&mut self) -> Option<MouthChunk> {
        (**self).pull_open()
    }

    fn pull_nod(&mut self) -> Option<MouthChunk> {
        (**self).pull_nod()
    }

    fn end_nod(&mut self) {
        (**self).end_nod();
    }

    fn set_speech_color(&mut self, color: SpeechColor) {
        (**self).set_speech_color(color);
    }

    fn set_listen_affect(&mut self, valence: f32, arousal: f32) {
        (**self).set_listen_affect(valence, arousal);
    }
}

/// Tone mouth. Speech is a windowed 180 Hz tone. A nod uses the same
/// generator as `horbm-voice` `backchannel.rs` (`render`), peak under 110.
#[derive(Debug, Default)]
pub struct StubMouth {
    cancels: u32,
    renders: u64,
    first_audio_ms: Option<u64>,
}

impl StubMouth {
    pub fn new() -> Self {
        Self {
            cancels: 0,
            renders: 0,
            first_audio_ms: None,
        }
    }

    pub fn cancels(&self) -> u32 {
        self.cancels
    }
}

impl Mouth for StubMouth {
    fn speak_chunk(&mut self, chunk: SpeakChunk<'_>) -> MouthChunk {
        self.renders = self.renders.saturating_add(1);
        let started = std::time::Instant::now();
        if chunk.kind == ChunkKind::Speech && chunk.index == 0 {
            self.first_audio_ms = None;
        }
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
        let chunk = MouthChunk { pcm };
        if chunk.audible() && self.first_audio_ms.is_none() {
            self.first_audio_ms = Some(started.elapsed().as_millis() as u64);
        }
        chunk
    }

    fn cancel(&mut self) {
        self.cancels = self.cancels.saturating_add(1);
        self.first_audio_ms = None;
    }

    fn renders(&self) -> u64 {
        self.renders
    }

    fn name(&self) -> &str {
        "stub"
    }

    fn first_audio_ms(&self) -> Option<u64> {
        self.first_audio_ms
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
        assert_eq!(mouth.renders(), 2);
        mouth.cancel();
        assert_eq!(mouth.cancels(), 1);
    }
}
