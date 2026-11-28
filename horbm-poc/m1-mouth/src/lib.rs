//! Clear mouth for the HORBM proof of concept.
//!
//! One frame is 80 ms at 16 kHz (1 280 samples). Piper runs through
//! sherpa-onnx on CPU. rubato turns the model rate into 16 kHz.
//! The [`Mouth`] signature matches `s3-duplex`.

mod mouth;
mod resample;

pub use mouth::{
    cap_threads, clause_cut, clause_list, data_dir, first_clause, normalize_tts, voice_files,
    ChunkKind, Engine, Mouth, MouthChunk, PiperMouth, SpeakChunk, VoiceFiles, BENCH_SENTENCES,
    FRAME_MS, FRAME_SAMPLES, SAMPLE_RATE,
};

/// Nearest rank. Same index as S2: `round((n - 1) * p)` on a sorted sample.
pub fn nearest_rank(sorted: &[u64], p: f64) -> Option<u64> {
    if sorted.is_empty() {
        return None;
    }
    let index = ((sorted.len() - 1) as f64 * p).round() as usize;
    sorted.get(index).copied()
}

/// Mouth gates for one bench. RTF under 1, first audio under 200 ms,
/// full-chunk p95 under 80 ms. A missing p95 does not pass.
pub fn gates_pass(rtf: f64, first_audio_us: u64, p95_us: Option<u64>) -> bool {
    rtf < 1.0 && first_audio_us < 200_000 && p95_us.is_some_and(|us| us < 80_000)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rank_matches_the_s2_index() {
        let sample = [10u64, 20, 30, 40];
        assert_eq!(nearest_rank(&sample, 0.5), Some(30));
        assert_eq!(nearest_rank(&sample, 0.95), Some(40));
        assert_eq!(nearest_rank(&[], 0.5), None);
    }

    #[test]
    fn gates_use_the_stated_limits() {
        assert!(gates_pass(0.3, 19_000, Some(20_000)));
        assert!(!gates_pass(1.0, 19_000, Some(20_000)));
        assert!(!gates_pass(0.3, 200_000, Some(20_000)));
        assert!(!gates_pass(0.3, 19_000, Some(80_000)));
        assert!(!gates_pass(0.3, 19_000, None));
    }
}
