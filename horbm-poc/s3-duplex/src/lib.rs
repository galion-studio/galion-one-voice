//! Duplex-feel loop for the HORBM proof of concept.
//!
//! One tick is one 80 ms frame at 16 kHz. The ear and the mouth share that
//! clock. The default mouth is Matcha through sherpa-onnx, on its own worker
//! so the tick does not wait. `--mouth piper` is the same worker. `--mouth
//! chimera` keeps the physical mouth. A nod is an `m2-expressive` gesture
//! whose F0 contour is written to `VoiceSource.f0`. The brain is an in-memory
//! English prefix hook plus the covering-card check. A miss is exactly [`MISS`].
//!
//! No GPU, no socket, no paid API. Timing belongs on the laptop, not here.

mod backchannel;
mod chimera_mouth;
mod color;
mod dict;
mod duplex;
mod eot;
mod live;
mod measure;
mod mouth;
mod neural;
mod partials;
mod prefix;
mod prosody;
mod select;
mod vosk;
mod wav;

pub use chimera_mouth::ChimeraSpeak;
pub use color::SpeechColor;
pub use dict::{cmudict_path, load_cmudict};
pub use duplex::{
    gap_ms, AnswerLine, DraftCard, Duplex, Event, FrameOut, PrefixHint, SpeechCut,
    SENTENCE_PAUSE_MS,
};
pub use measure::{measure, measure_with, Report};
pub use mouth::{ChunkKind, Mouth, MouthChunk, SpeakChunk, StubMouth};
pub use partials::{Partials, ScriptedPartials};
pub use prefix::{first_clause, fixture_cards, Card, PrefixIndex, MISS, MISS_ID, RANK_MARGIN};
pub use prosody::Ear;
pub use select::{open_mouth, parse_mouth, MouthKind};
pub use vosk::VoskPartials;
pub use wav::{read_wav, write_wav, WavError};
pub use m2_expressive::{fargan_ready, resample_16_to_24, resample_24_to_16};

/// Locked frame. `galion-conductor` `clock.rs` and `horbm-duplex` (`FRAME_MS`).
pub const FRAME_MS: u32 = 80;
/// 16 kHz mono. Same clock as `horbm-voice`.
pub const SAMPLE_RATE: u32 = 16_000;
/// 1 280 samples. 16 kHz × 80 ms.
pub const FRAME_SAMPLES: usize = 1_280;

/// Barge-in lock. `LOCKS.toml` `[gates] barge_in_max_ms`, via `galion-conductor`.
pub const BARGE_LOCK_MS: u32 = 200;
/// Duck on the first overlapping frame. `galion-conductor` `DUCK_MS`.
pub const DUCK_MS: u32 = 80;
/// Silence is armed when the next frame would play past the lock.
/// `galion-conductor` `PAUSE_MS` equals [`BARGE_LOCK_MS`]. The stop lands
/// on the frame that starts at 160 ms.
pub const BARGE_STOP_MS: u32 = 160;

const _: () = assert!(SAMPLE_RATE as usize * FRAME_MS as usize / 1000 == FRAME_SAMPLES);
const _: () = assert!(BARGE_STOP_MS == FRAME_MS * 2);
const _: () = assert!(BARGE_STOP_MS < BARGE_LOCK_MS);
const _: () = assert!(DUCK_MS == FRAME_MS);

/// Cap OpenMP and OpenBLAS at two threads before a Vosk library is opened.
/// The loop itself is one thread. `set_var` is safe on 1.83 and unsafe on
/// newer toolchains; the block covers both.
pub fn cap_blas_threads() {
    #[allow(unused_unsafe)]
    unsafe {
        std::env::set_var("OMP_NUM_THREADS", "2");
        std::env::set_var("OPENBLAS_NUM_THREADS", "2");
    }
}
