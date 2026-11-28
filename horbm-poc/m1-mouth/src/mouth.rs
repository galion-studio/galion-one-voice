//! Mouth plug. The trait is the one in `s3-duplex` `mouth.rs`.
//! Speech is Piper (or Matcha, behind the engine flag). A backchannel
//! does not move the speech buffer. `cancel` drops that buffer.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use sherpa_onnx::{
    GenerationConfig, OfflineTts, OfflineTtsConfig, OfflineTtsMatchaModelConfig,
    OfflineTtsModelConfig, OfflineTtsVitsModelConfig,
};

use crate::resample::to_16k;

/// Locked frame. Same clock as `s3-duplex` and `horbm-voice`.
pub const FRAME_MS: u32 = 80;
pub const SAMPLE_RATE: u32 = 16_000;
pub const FRAME_SAMPLES: usize = 1_280;

const _: () = assert!(SAMPLE_RATE as usize * FRAME_MS as usize / 1000 == FRAME_SAMPLES);

/// The five lines S2 measured. Wording and punctuation are unchanged.
pub const BENCH_SENTENCES: [&str; 5] = [
    "The kettle is on the stove.",
    "Hello from the physical voice today.",
    "She said the cat sat on the mat.",
    "How are you doing today?",
    "Please speak this short English line.",
];

/// Speech is the answer. A backchannel is a nod and must not move the
/// speech buffer.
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
///
/// S3 stores `[i16; 1280]`. That is the plug. Samples are converted from
/// the 16 kHz float buffer at the boundary.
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

/// S3 calls this once per 80 ms tick.
///
/// [`Mouth::cancel`] drops speech audio. The next speech chunk with
/// `index == 0` starts clean. A backchannel must not count as that reset.
pub trait Mouth {
    fn speak_chunk(&mut self, chunk: SpeakChunk<'_>) -> MouthChunk;
    fn cancel(&mut self);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    Piper,
    Matcha,
}

impl Engine {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "piper" => Some(Self::Piper),
            "matcha" => Some(Self::Matcha),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Piper => "piper",
            Self::Matcha => "matcha",
        }
    }
}

/// Files the fetch scripts write under `horbm-poc/data/`. Not committed.
#[derive(Clone, Debug)]
pub struct VoiceFiles {
    pub engine: Engine,
    pub model: PathBuf,
    pub tokens: PathBuf,
    pub lexicon: PathBuf,
    pub vocoder: Option<PathBuf>,
}

impl VoiceFiles {
    pub fn ready(&self) -> bool {
        self.model.is_file()
            && self.tokens.is_file()
            && self.lexicon.is_file()
            && match self.engine {
                Engine::Piper => true,
                Engine::Matcha => self.vocoder.as_ref().is_some_and(|path| path.is_file()),
            }
    }

    pub fn missing(&self) -> Vec<&Path> {
        let mut out = Vec::new();
        if !self.model.is_file() {
            out.push(self.model.as_path());
        }
        if !self.tokens.is_file() {
            out.push(self.tokens.as_path());
        }
        if !self.lexicon.is_file() {
            out.push(self.lexicon.as_path());
        }
        if self.engine == Engine::Matcha {
            match &self.vocoder {
                Some(path) if !path.is_file() => out.push(path.as_path()),
                None => {}
                _ => {}
            }
        }
        out
    }
}

/// `HORBM_DATA`, or `horbm-poc/data` beside this crate.
pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("HORBM_DATA") {
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../data")
}

pub fn voice_files(engine: Engine) -> VoiceFiles {
    let data = data_dir();
    match engine {
        Engine::Piper => VoiceFiles {
            engine,
            model: data.join("piper/vits-piper-en_US-ljspeech-medium/en_US-ljspeech-medium.onnx"),
            tokens: data.join("piper/vits-piper-en_US-ljspeech-medium/tokens.txt"),
            lexicon: data.join("piper/lexicon-en-us.txt"),
            vocoder: None,
        },
        Engine::Matcha => VoiceFiles {
            engine,
            model: data.join("matcha/matcha-icefall-en_US-ljspeech/model-steps-3.onnx"),
            tokens: data.join("matcha/matcha-icefall-en_US-ljspeech/tokens.txt"),
            lexicon: data.join("piper/lexicon-en-us.txt"),
            vocoder: Some(data.join("matcha/vocos-22khz-univ.onnx")),
        },
    }
}

/// Words that start a following phrase. The cut is before the first of
/// these once the left side already has three words.
const PHRASE_BOUNDARY: &[&str] = &[
    "on", "in", "at", "to", "for", "with", "from", "of", "by", "about", "into", "over", "under",
    "and", "but", "or", "because", "that", "which", "when", "while", "if", "after", "before",
];

/// Two-word cut from `s3-duplex` `first_clause`. Atomic lines are not used
/// here: the bench is not a card. `m1-say --bench` still uses this cut.
/// The duplex Matcha and Piper mouths use [`clause_cut`] instead.
pub fn first_clause(text: &str) -> (String, String) {
    let text = text.trim();
    if text.is_empty() {
        return (String::new(), String::new());
    }
    let words = text.split_whitespace().count();
    if words <= 2 {
        return (text.to_string(), String::new());
    }
    let mut index = 0usize;
    let mut rest_at = None;
    for (seen, word) in text.split_whitespace().enumerate() {
        let pos = text[index..]
            .find(word)
            .map(|off| index + off)
            .unwrap_or(index);
        if seen == 2 {
            rest_at = Some(pos);
            break;
        }
        index = pos + word.len();
    }
    match rest_at {
        Some(at) => (text[..at].trim_end().to_string(), text[at..].to_string()),
        None => (text.to_string(), String::new()),
    }
}

/// Newlines and other whitespace become single spaces.
/// sherpa logs U+000A when a newline reaches the text.
pub fn normalize_tts(text: &str) -> String {
    let mut out = String::new();
    let mut gap = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            gap = true;
            continue;
        }
        if gap && !out.is_empty() {
            out.push(' ');
        }
        gap = false;
        out.push(ch);
    }
    out
}

/// First neural chunk, then the rest.
///
/// A comma, semicolon, or colon ends the chunk when the left side has
/// 3 to 8 words. Otherwise the cut is before the first phrase boundary
/// that leaves 3, 4, or 5 words, and if there is none, after the fifth
/// word. Five words or fewer stay whole. This is not the two-word bench cut.
pub fn clause_cut(text: &str) -> (String, String) {
    let cleaned = normalize_tts(text);
    let text = cleaned.as_str();
    if text.is_empty() {
        return (String::new(), String::new());
    }
    let words: Vec<&str> = text.split_whitespace().collect();
    if words.len() <= 5 {
        return (text.to_string(), String::new());
    }
    if let Some(split) = split_at_mark(text) {
        return split;
    }
    let last = words.len().min(6);
    for index in 3..last {
        if PHRASE_BOUNDARY.contains(&bare_word(words[index]).as_str()) {
            return split_before_word(text, index);
        }
    }
    split_before_word(text, 5)
}

/// Every clause, in order. The duplex mouth synthesizes the head while
/// the next piece is still queued.
pub fn clause_list(text: &str) -> Vec<String> {
    let mut rest = text.trim().to_string();
    let mut out = Vec::new();
    while !rest.is_empty() {
        let (head, tail) = clause_cut(&rest);
        if head.is_empty() {
            break;
        }
        out.push(head);
        let tail = tail.trim().to_string();
        if tail == rest {
            break;
        }
        rest = tail;
    }
    out
}

fn bare_word(word: &str) -> String {
    word.trim_matches(|ch: char| !ch.is_ascii_alphabetic())
        .to_ascii_lowercase()
}

fn split_at_mark(text: &str) -> Option<(String, String)> {
    let mut index = 0usize;
    for ch in text.chars() {
        if ch == ',' || ch == ';' || ch == ':' {
            let left = text[..=index].trim();
            let right = text[index + ch.len_utf8()..].trim();
            let n = left.split_whitespace().count();
            if (3..=8).contains(&n) && !right.is_empty() {
                return Some((left.to_string(), right.to_string()));
            }
        }
        index += ch.len_utf8();
    }
    None
}

fn split_before_word(text: &str, word_index: usize) -> (String, String) {
    let mut index = 0usize;
    for (seen, word) in text.split_whitespace().enumerate() {
        let pos = text[index..]
            .find(word)
            .map(|off| index + off)
            .unwrap_or(index);
        if seen == word_index {
            return (text[..pos].trim().to_string(), text[pos..].to_string());
        }
        index = pos + word.len();
    }
    (text.trim().to_string(), String::new())
}

/// One intra-op thread. Call before the TTS library is created.
pub fn cap_threads() {
    #[allow(unused_unsafe)]
    unsafe {
        std::env::set_var("OMP_NUM_THREADS", "1");
        std::env::set_var("OPENBLAS_NUM_THREADS", "1");
        std::env::set_var("MKL_NUM_THREADS", "1");
    }
}

struct Play {
    pcm: Vec<f32>,
    cursor: usize,
    parts: Vec<String>,
    last_take: usize,
}

impl Play {
    fn new() -> Self {
        Self {
            pcm: Vec::new(),
            cursor: 0,
            parts: Vec::new(),
            last_take: 0,
        }
    }

    fn reset(&mut self) {
        self.pcm.clear();
        self.cursor = 0;
        self.parts.clear();
        self.last_take = 0;
    }

    fn has_part(&self, text: &str) -> bool {
        self.parts.iter().any(|part| part == text)
    }

    fn append(&mut self, text: &str, samples: &[f32]) {
        self.parts.push(text.to_string());
        self.pcm.extend_from_slice(samples);
    }

    fn pending(&self) -> usize {
        self.pcm.len().saturating_sub(self.cursor)
    }

    fn take(&mut self) -> MouthChunk {
        let mut pcm = [0i16; FRAME_SAMPLES];
        let n = self.pending().min(FRAME_SAMPLES);
        for i in 0..n {
            pcm[i] = f32_to_i16(self.pcm[self.cursor + i]);
        }
        self.cursor += n;
        self.last_take = n;
        MouthChunk { pcm }
    }
}

fn f32_to_i16(sample: f32) -> i16 {
    if !sample.is_finite() {
        return 0;
    }
    let scaled = (sample * 32767.0).round();
    scaled.clamp(-32768.0, 32767.0) as i16
}

fn quiet_nod() -> MouthChunk {
    let mut pcm = [0i16; FRAME_SAMPLES];
    let peak = 80.0f32;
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

fn nod_frame(samples: &[f32]) -> MouthChunk {
    let mut chunk = MouthChunk::silence();
    let n = samples.len().min(FRAME_SAMPLES);
    if n == 0 {
        return quiet_nod();
    }
    let mut peak = 0.0f32;
    for sample in &samples[..n] {
        if sample.is_finite() {
            peak = peak.max(sample.abs());
        }
    }
    if peak == 0.0 {
        return quiet_nod();
    }
    let gain = 100.0 / (peak * 32767.0);
    for i in 0..n {
        let sample = samples[i];
        if sample.is_finite() {
            chunk.pcm[i] = f32_to_i16(sample * gain);
        }
    }
    chunk
}

/// Piper or Matcha, one CPU thread, 16 kHz frames.
pub struct PiperMouth {
    engine: Engine,
    tts: OfflineTts,
    model_hz: u32,
    play: Play,
    nods: HashMap<String, MouthChunk>,
    error: Option<String>,
    last_synth_us: u64,
    last_callback_calls: u32,
    last_first_callback_us: Option<u64>,
    /// Speaking rate. 1.0 is the model default. The duplex loop sets this
    /// from the brain's prosody rate and clamps it to 0.80..=1.30.
    speed: f32,
}

impl PiperMouth {
    pub fn open(files: &VoiceFiles) -> Result<Self, String> {
        Self::open_in(files, true)
    }

    /// `cap` sets the process OpenMP and BLAS thread caps to 1.
    /// The duplex loop leaves those at 2 for Vosk and passes `false`.
    /// sherpa itself still uses `num_threads = 1`.
    pub fn open_in(files: &VoiceFiles, cap: bool) -> Result<Self, String> {
        if !files.ready() {
            let missing: Vec<_> = files
                .missing()
                .iter()
                .map(|path| path.display().to_string())
                .collect();
            return Err(format!(
                "voice files missing: {}. Run scripts/fetch-voice.sh{}",
                missing.join(", "),
                if files.engine == Engine::Matcha {
                    " and scripts/fetch-matcha.sh"
                } else {
                    ""
                }
            ));
        }
        if cap {
            cap_threads();
        }
        let tts = match files.engine {
            Engine::Piper => open_piper(files)?,
            Engine::Matcha => open_matcha(files)?,
        };
        let model_hz = tts.sample_rate();
        if model_hz <= 0 {
            return Err("model reported a sample rate of 0".to_string());
        }
        Ok(Self {
            engine: files.engine,
            tts,
            model_hz: model_hz as u32,
            play: Play::new(),
            nods: HashMap::new(),
            error: None,
            last_synth_us: 0,
            last_callback_calls: 0,
            last_first_callback_us: None,
            speed: 1.0,
        })
    }

    /// Next synthesis uses this speed. Non-finite values stay at 1.
    pub fn set_speed(&mut self, speed: f32) {
        self.speed = if speed.is_finite() {
            speed.clamp(0.80, 1.30)
        } else {
            1.0
        };
    }

    pub fn engine(&self) -> Engine {
        self.engine
    }

    pub fn model_hz(&self) -> u32 {
        self.model_hz
    }

    pub fn pending(&self) -> usize {
        self.play.pending()
    }

    pub fn last_take(&self) -> usize {
        self.play.last_take
    }

    pub fn last_error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn last_synth_us(&self) -> u64 {
        self.last_synth_us
    }

    pub fn last_callback_calls(&self) -> u32 {
        self.last_callback_calls
    }

    pub fn last_first_callback_us(&self) -> Option<u64> {
        self.last_first_callback_us
    }

    /// 16 kHz float audio synthesized for the current utterance.
    pub fn samples(&self) -> &[f32] {
        &self.play.pcm
    }

    /// One whole piece, already at 16 kHz. The duplex worker calls this
    /// off the 80 ms tick. [`Mouth::speak_chunk`] still synthesizes inline;
    /// `m1-say` measures that path.
    pub fn synthesize(&mut self, text: &str) -> Result<Vec<f32>, String> {
        self.synth(text)
    }

    fn synth(&mut self, text: &str) -> Result<Vec<f32>, String> {
        let cleaned = normalize_tts(text);
        if cleaned.is_empty() {
            return Err("synthesis text was empty".to_string());
        }
        let text = cleaned.as_str();
        let started = Instant::now();
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let first: std::sync::Arc<std::sync::Mutex<Option<std::time::Duration>>> =
            std::sync::Arc::new(std::sync::Mutex::new(None));
        let calls_cb = calls.clone();
        let first_cb = first.clone();
        let clock = Instant::now();
        let config = GenerationConfig {
            sid: 0,
            speed: self.speed,
            silence_scale: 0.2,
            ..GenerationConfig::default()
        };
        let audio = self
            .tts
            .generate_with_config(
                text,
                &config,
                Some(move |_samples: &[f32], _progress: f32| {
                    calls_cb.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if let Ok(mut slot) = first_cb.lock() {
                        if slot.is_none() {
                            *slot = Some(clock.elapsed());
                        }
                    }
                    true
                }),
            )
            .ok_or_else(|| format!("synthesis returned nothing for {text:?}"))?;
        self.last_synth_us = started.elapsed().as_micros() as u64;
        self.last_callback_calls = calls.load(std::sync::atomic::Ordering::Relaxed);
        self.last_first_callback_us = first
            .lock()
            .ok()
            .and_then(|slot| slot.map(|duration| duration.as_micros() as u64));
        let native = audio.samples();
        if native.is_empty() {
            return Err(format!("synthesis produced no samples for {text:?}"));
        }
        if native.iter().any(|sample| !sample.is_finite()) {
            return Err("synthesis produced a non-finite sample".to_string());
        }
        let rate = audio.sample_rate();
        if rate <= 0 {
            return Err("synthesis reported a sample rate of 0".to_string());
        }
        let mut pcm = to_16k(native, rate as u32)?;
        let peak = pcm
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        if peak == 0.0 {
            return Err(format!("synthesis was silent for {text:?}"));
        }
        if peak > 1.0 {
            let gain = 0.99 / peak;
            for sample in &mut pcm {
                *sample *= gain;
            }
        }
        Ok(pcm)
    }

    fn nod(&mut self, text: &str) -> MouthChunk {
        if let Some(cached) = self.nods.get(text) {
            return cached.clone();
        }
        let frame = match self.synth(text) {
            Ok(pcm) => nod_frame(&pcm),
            Err(_) => quiet_nod(),
        };
        self.nods.insert(text.to_string(), frame.clone());
        frame
    }
}

impl Mouth for PiperMouth {
    fn speak_chunk(&mut self, chunk: SpeakChunk<'_>) -> MouthChunk {
        self.last_synth_us = 0;
        if chunk.kind == ChunkKind::Backchannel {
            let text = chunk.text.trim();
            if text.is_empty() {
                return MouthChunk::silence();
            }
            return self.nod(text);
        }
        let text = chunk.text.trim();
        if chunk.index == 0 {
            self.play.reset();
            self.error = None;
        }
        if text.is_empty() {
            self.play.last_take = 0;
            return MouthChunk::silence();
        }
        if chunk.index == 0 || !self.play.has_part(text) {
            match self.synth(text) {
                Ok(pcm) => {
                    self.error = None;
                    self.play.append(text, &pcm);
                }
                Err(err) => {
                    self.error = Some(err);
                    self.play.last_take = 0;
                    return MouthChunk::silence();
                }
            }
        }
        self.play.take()
    }

    fn cancel(&mut self) {
        self.play.reset();
        self.error = None;
        self.last_synth_us = 0;
    }
}

fn path_str(path: &Path) -> Result<String, String> {
    path.to_str()
        .map(str::to_string)
        .ok_or_else(|| format!("path is not utf-8: {}", path.display()))
}

fn open_piper(files: &VoiceFiles) -> Result<OfflineTts, String> {
    let config = OfflineTtsConfig {
        model: OfflineTtsModelConfig {
            vits: OfflineTtsVitsModelConfig {
                model: Some(path_str(&files.model)?),
                tokens: Some(path_str(&files.tokens)?),
                lexicon: Some(path_str(&files.lexicon)?),
                noise_scale: 0.667,
                noise_scale_w: 0.8,
                length_scale: 1.0,
                ..OfflineTtsVitsModelConfig::default()
            },
            num_threads: 1,
            debug: false,
            provider: Some("cpu".to_string()),
            ..OfflineTtsModelConfig::default()
        },
        max_num_sentences: 1,
        silence_scale: 0.2,
        ..OfflineTtsConfig::default()
    };
    OfflineTts::create(&config).ok_or_else(|| {
        "sherpa-onnx could not open the Piper voice. The lexicon and tokens must sit beside the onnx file.".to_string()
    })
}

fn open_matcha(files: &VoiceFiles) -> Result<OfflineTts, String> {
    let vocoder = files
        .vocoder
        .as_ref()
        .ok_or_else(|| "Matcha needs the vocos vocoder".to_string())?;
    let config = OfflineTtsConfig {
        model: OfflineTtsModelConfig {
            matcha: OfflineTtsMatchaModelConfig {
                acoustic_model: Some(path_str(&files.model)?),
                vocoder: Some(path_str(vocoder)?),
                tokens: Some(path_str(&files.tokens)?),
                lexicon: Some(path_str(&files.lexicon)?),
                noise_scale: 1.0,
                length_scale: 1.0,
                ..OfflineTtsMatchaModelConfig::default()
            },
            num_threads: 1,
            debug: false,
            provider: Some("cpu".to_string()),
            ..OfflineTtsModelConfig::default()
        },
        max_num_sentences: 1,
        silence_scale: 0.2,
        ..OfflineTtsConfig::default()
    };
    OfflineTts::create(&config).ok_or_else(|| {
        "sherpa-onnx could not open the Matcha voice. Check the acoustic model, vocoder, tokens, and lexicon.".to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clause_keeps_three_to_five_words() {
        assert_eq!(
            clause_cut("The kettle is on the hob."),
            ("The kettle is".into(), "on the hob.".into())
        );
        assert_eq!(
            clause_cut("The kettle is on the stove."),
            ("The kettle is".into(), "on the stove.".into())
        );
        assert_eq!(
            clause_cut("She said the cat sat on the mat."),
            ("She said the cat sat".into(), "on the mat.".into())
        );
        assert_eq!(
            clause_cut("Hello from the physical voice today."),
            ("Hello from the physical voice".into(), "today.".into())
        );
        assert_eq!(
            clause_cut("How are you doing today?"),
            ("How are you doing today?".into(), String::new())
        );
        assert_eq!(
            clause_cut("I don't know."),
            ("I don't know.".into(), String::new())
        );
        assert_eq!(
            clause_cut("Right here."),
            ("Right here.".into(), String::new())
        );
        assert_eq!(clause_cut("   "), (String::new(), String::new()));
        assert_eq!(normalize_tts(" \nThe kettle\r\nis \n"), "The kettle is");
        assert_eq!(
            clause_cut("The kettle is\non the hob."),
            ("The kettle is".into(), "on the hob.".into())
        );
        assert_eq!(
            clause_cut("Well, I think the kettle is downstairs today."),
            (
                "Well, I think the kettle".into(),
                "is downstairs today.".into()
            )
        );
        let marked = "The kettle is hot, so leave it.";
        assert_eq!(
            clause_cut(marked),
            ("The kettle is hot,".into(), "so leave it.".into())
        );
        assert_eq!(
            clause_list("The kettle is on the hob."),
            vec!["The kettle is".to_string(), "on the hob.".to_string()]
        );
    }

    #[test]
    fn the_kettle_line_splits_after_two_words() {
        assert_eq!(
            first_clause("The kettle is on the stove."),
            ("The kettle".into(), "is on the stove.".into())
        );
        assert_eq!(
            first_clause("The kettle"),
            ("The kettle".into(), String::new())
        );
        assert_eq!(first_clause("   "), (String::new(), String::new()));
    }

    #[test]
    fn a_frame_is_1280_and_cancel_drops_it() {
        let mut play = Play::new();
        play.append("The kettle", &[0.5; 2_000]);
        let frame = play.take();
        assert_eq!(play.last_take, FRAME_SAMPLES);
        assert!(frame.audible());
        assert_eq!(play.pending(), 2_000 - FRAME_SAMPLES);
        play.reset();
        assert_eq!(play.pending(), 0);
        assert!(!play.take().audible());
    }

    #[test]
    fn a_second_append_does_not_rewind() {
        let mut play = Play::new();
        play.append("The kettle", &[0.2; FRAME_SAMPLES]);
        let _ = play.take();
        assert_eq!(play.pending(), 0);
        play.append("is on the stove.", &[0.2; FRAME_SAMPLES]);
        assert_eq!(play.pending(), FRAME_SAMPLES);
        assert!(play.has_part("The kettle"));
        assert!(!play.has_part("other"));
    }

    #[test]
    fn piper_hello_is_audible_when_the_voice_is_installed() {
        let files = voice_files(Engine::Piper);
        if !files.ready() {
            eprintln!("piper voice absent, synthesis not measured");
            return;
        }
        let mut mouth = PiperMouth::open(&files).expect("open piper");
        let chunk = mouth.speak_chunk(SpeakChunk {
            text: "Hello.",
            index: 0,
            kind: ChunkKind::Speech,
        });
        assert!(
            mouth.last_error().is_none(),
            "{}",
            mouth.last_error().unwrap_or("")
        );
        assert!(chunk.audible());
        assert_eq!(mouth.model_hz(), 22_050);
        let pending = mouth.pending();
        let nod = mouth.speak_chunk(SpeakChunk {
            text: "yeah",
            index: 0,
            kind: ChunkKind::Backchannel,
        });
        assert!(nod.audible());
        assert!(nod.peak() <= 110, "nod peak {}", nod.peak());
        assert_eq!(mouth.pending(), pending);
        mouth.cancel();
        assert_eq!(mouth.pending(), 0);
    }
}
