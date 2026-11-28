// SPDX-License-Identifier: MIT
//! English text → CHIMERA gestures → 80 ms audio and articulator poses.
//!
//! The phoneme path is CHIMERA's, unmodified: `EnglishG2P` (CMUdict, or its
//! letter-to-sound rules) and `plan_phrases`. The body is `HumanVoice`.
//! Credit: Jameson Hodge, https://github.com/jamesondh/chimera-vocal-synth (MIT).
//!
//! The first 80 ms are rendered after the first clause is planned and before
//! the rest of the text is turned into phonemes.

use std::io::Read;
use std::time::Instant;

use chimera::anatomy::human::{ArticKey, BodyName, N_ARTIC};
use chimera::math::js_round;
use chimera::phonetics::english::{EnglishG2P, Phrase};
use chimera::phonetics::planner::{plan_phrases, PhraseInput, PlanOptions};
use chimera::phonetics::Plan;
use chimera::voice::human_voice::{oversample_for, HumanVoice, SourcePatch, VoiceTelemetry};

use crate::clause::split_clause;
use crate::mood::Prosody;

/// Output rate of `chimera render text` (`chimera-cli` `FS`).
pub const SAMPLE_RATE: f64 = 48_000.0;
/// Duplex quantum. 48_000 * 80 / 1000 = 3840, which is 30 blocks of 128.
pub const CHUNK_MS: u32 = 80;
pub const CHUNK_SAMPLES: usize = (SAMPLE_RATE as usize) * (CHUNK_MS as usize) / 1000;
/// Same onset `chimera render text` uses (`render.rs` `say_phrases`, t0 = 0.05).
const TEXT_LEAD_S: f64 = 0.05;
/// The duplex mouth pulls 80 ms at a time. The 50 ms lead would leave almost
/// none of the word in that first chunk, so [`Speaker::start_at`] can pass 0.
pub const DUPLEX_LEAD_S: f64 = 0.0;
/// Duplex clock. 80 ms is 1280 samples, the same quantum as `s1-chimera`.
pub const DUPLEX_RATE: f64 = 16_000.0;
/// Same tail `say_phrases` renders after `plan.end`.
const TAIL_S: f64 = 0.3;

/// Five fixed lines for the laptop bench. Original. Not a copyrighted list.
pub const BENCH_SENTENCES: [&str; 5] = [
    "The kettle is on the stove.",
    "Hello from the physical voice today.",
    "She said the cat sat on the mat.",
    "How are you doing today?",
    "Please speak this short English line.",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// This chunk was rendered before the rest of the text was planned.
    BeforeRest,
    AfterRest,
}

impl When {
    pub fn as_str(self) -> &'static str {
        match self {
            When::BeforeRest => "before_rest",
            When::AfterRest => "after_rest",
        }
    }
}

/// One 80 ms quantum. Audio is handed to the callback, not stored here.
#[derive(Clone, Debug)]
pub struct ChunkMeta {
    pub index: u32,
    pub samples: usize,
    pub when: When,
    pub compute_us: u64,
    /// Seconds from the start of this utterance.
    pub t0_s: f64,
    pub artic: [f32; N_ARTIC],
    pub f0_hz: f64,
    pub velum: f64,
    pub gate: f64,
    pub clock_s: f64,
    pub rms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    PlanFirst,
    Chunk,
    PlanRest,
}

#[derive(Clone, Debug)]
pub struct SayReport {
    pub first_clause: String,
    pub rest: String,
    pub ipa_first: String,
    pub ipa_rest: String,
    pub prosody: Prosody,
    pub f0_hz: f64,
    /// Plan of the first clause, plus the first chunk, until that chunk exists.
    pub ttfa: std::time::Duration,
    pub plan_first_us: u64,
    pub plan_rest_us: u64,
    pub chunks: Vec<ChunkMeta>,
    pub samples: usize,
    pub nonfinite: u64,
    pub steps: Vec<Step>,
    pub dict_loaded: bool,
}

impl SayReport {
    pub fn audio_s(&self) -> f64 {
        self.samples as f64 / SAMPLE_RATE
    }

    /// Plan time plus render time. Disk writes in the callback are outside this.
    pub fn compute_us(&self) -> u64 {
        self.plan_first_us
            + self.plan_rest_us
            + self.chunks.iter().map(|c| c.compute_us).sum::<u64>()
    }

    pub fn rtf(&self) -> f64 {
        let audio = self.audio_s();
        if audio <= 0.0 {
            return f64::INFINITY;
        }
        (self.compute_us() as f64 / 1.0e6) / audio
    }

    /// Render time of every full 80 ms chunk. The short tail is left out.
    pub fn full_chunk_us(&self) -> Vec<u64> {
        self.chunks
            .iter()
            .filter(|c| c.samples == CHUNK_SAMPLES)
            .map(|c| c.compute_us)
            .collect()
    }
}

struct OpenSpeech {
    stop: f64,
    index: u32,
    rest_planned: bool,
    cont_t0: f64,
    origin: f64,
    prosody: Prosody,
    f0: f64,
    energy: f64,
}

pub struct Speaker {
    voice: HumanVoice,
    g2p: EnglishG2P,
    body: BodyName,
    pub dict_loaded: bool,
    tele: VoiceTelemetry,
    chunk_samples: usize,
    speech: Option<OpenSpeech>,
}

impl Speaker {
    /// Build the airway and, if `dict` is set, load CMUdict text (already gunzipped).
    /// One silent block runs here so the first timed chunk is not the buffer-sizing step.
    pub fn warmup(dict: Option<&str>, body: BodyName) -> Result<Self, String> {
        Self::warmup_at(dict, body, SAMPLE_RATE)
    }

    /// Male airway at [`DUPLEX_RATE`] for the 80 ms mouth.
    pub fn duplex(dict: Option<&str>) -> Result<Self, String> {
        Self::warmup_at(dict, BodyName::Male, DUPLEX_RATE)
    }

    /// Same warmup as [`Self::warmup`] at `sample_rate` Hz.
    pub fn warmup_at(dict: Option<&str>, body: BodyName, sample_rate: f64) -> Result<Self, String> {
        if !sample_rate.is_finite() || sample_rate < 8_000.0 {
            return Err("sample rate must be a finite number of at least 8000 Hz".into());
        }
        chimera::init();
        let mut g2p = EnglishG2P::new();
        let dict_loaded = if let Some(text) = dict {
            g2p.load_dict(text);
            g2p.is_loaded()
        } else {
            false
        };
        let mut voice = HumanVoice::new(sample_rate, body.body(), oversample_for(sample_rate));
        let mut scratch = [0.0f32; 128];
        voice.render(&mut scratch);
        Ok(Self {
            voice,
            g2p,
            body,
            dict_loaded,
            tele: VoiceTelemetry::default(),
            chunk_samples: chunk_len(sample_rate),
            speech: None,
        })
    }

    pub fn chunk_samples(&self) -> usize {
        self.chunk_samples
    }

    /// True while a [`Self::start_at`] utterance still has samples to pull.
    pub fn speech_open(&self) -> bool {
        self.speech.is_some()
    }

    /// Drop the open gestural score. The next [`Self::start_at`] begins clean.
    pub fn cancel_speech(&mut self) {
        self.voice.cancel_score();
        self.speech = None;
    }

    /// Plan `text` and do not render. [`Self::next_chunk`] pulls one 80 ms piece.
    /// `lead_s` is the silence before the first gesture. [`DUPLEX_LEAD_S`] is 0.
    /// The offline [`Self::say`] path keeps the 50 ms chimera-cli lead.
    pub fn start_at(&mut self, text: &str, prosody: Prosody, lead_s: f64) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("text is empty".into());
        }
        let lead_s = if lead_s.is_finite() && lead_s >= 0.0 {
            lead_s
        } else {
            TEXT_LEAD_S
        };
        self.voice.cancel_score();
        let origin = self.voice.clock;
        let f0 = text_f0(self.body) * (prosody.pitch_st / 12.0).exp2();
        self.voice.set_source(&SourcePatch::f0(f0));
        let phrases = self.g2p.to_phrases(text);
        let plan = plan_lead(&phrases, self.body, prosody, origin, f0, lead_s);
        self.voice.schedule(&plan.gestures);
        let cont_t0 = continuation_t0(text, plan.end, &phrases);
        self.speech = Some(OpenSpeech {
            stop: plan.end + TAIL_S,
            index: 0,
            rest_planned: false,
            cont_t0,
            origin,
            prosody,
            f0,
            energy: prosody.energy,
        });
        Ok(())
    }

    /// One chunk. On the second pull, `rest` is planned once, at the first
    /// clause's continuation time, then rendered. Later pulls ignore `rest`.
    /// A finished utterance returns silence and closes.
    pub fn next_chunk(&mut self, rest: Option<&str>) -> Result<Vec<f32>, String> {
        let Some(speech) = &self.speech else {
            return Ok(vec![0.0; self.chunk_samples]);
        };
        let index = speech.index;
        let mut stop = speech.stop;
        let energy = speech.energy;
        let origin = speech.origin;
        let prosody = speech.prosody;
        let f0 = speech.f0;
        let cont_t0 = speech.cont_t0;
        let rest_planned = speech.rest_planned;
        if index > 0 && !rest_planned {
            let rest = rest.unwrap_or("").trim().to_string();
            if !rest.is_empty() {
                let phrases = self.g2p.to_phrases(&rest);
                let plan = plan_from(&phrases, self.body, prosody, cont_t0, f0);
                self.voice.schedule(&plan.gestures);
                stop = plan.end + TAIL_S;
            }
            if let Some(speech) = self.speech.as_mut() {
                speech.rest_planned = true;
                speech.stop = stop;
            }
        }
        let n = samples_until(self.voice.clock, stop, self.voice.fs_out).min(self.chunk_samples);
        if n == 0 {
            self.speech = None;
            return Ok(vec![0.0; self.chunk_samples]);
        }
        let mut buf = vec![0.0; self.chunk_samples];
        let mut nonfinite = 0u64;
        let when = if index == 0 {
            When::BeforeRest
        } else {
            When::AfterRest
        };
        let _ = self.render_chunk(&mut buf, n, when, index, origin, energy, &mut nonfinite);
        if let Some(speech) = self.speech.as_mut() {
            speech.index = speech.index.saturating_add(1);
            if samples_until(self.voice.clock, speech.stop, self.voice.fs_out) == 0 {
                self.speech = None;
            }
        }
        Ok(buf)
    }

    pub fn body(&self) -> BodyName {
        self.body
    }

    /// Speak `text`. The callback receives each chunk as soon as it exists.
    /// The rest of the text is not passed to G2P until the first chunk has been built.
    /// `incremental`: plan and render the first clause before G2P of the rest.
    /// `false` plans the whole line in one CHIMERA call (a comparison, not the duplex path).
    pub fn say<F>(
        &mut self,
        text: &str,
        prosody: Prosody,
        incremental: bool,
        mut on_chunk: F,
    ) -> Result<SayReport, String>
    where
        F: FnMut(&[f32], &ChunkMeta),
    {
        let text = text.trim();
        if text.is_empty() {
            return Err("text is empty".into());
        }
        let (first, rest) = if incremental {
            split_clause(text)
        } else {
            (text.to_string(), String::new())
        };
        let started = Instant::now();
        let mut steps = Vec::new();

        self.speech = None;
        self.voice.cancel_score();
        let origin = self.voice.clock;
        let f0 = text_f0(self.body) * (prosody.pitch_st / 12.0).exp2();
        self.voice.set_source(&SourcePatch::f0(f0));

        let plan_first_at = Instant::now();
        let first_phrases = self.g2p.to_phrases(&first);
        let first_plan = plan_at(&first_phrases, self.body, prosody, origin, f0);
        self.voice.schedule(&first_plan.gestures);
        let plan_first_us = plan_first_at.elapsed().as_micros() as u64;
        steps.push(Step::PlanFirst);
        let ipa_first = show_phrases(&first_phrases);

        let mut buf = vec![0.0f32; self.chunk_samples];
        let mut chunks = Vec::new();
        let mut samples = 0usize;
        let mut nonfinite = 0u64;
        let ttfa;

        {
            let meta = self.render_chunk(
                &mut buf,
                self.chunk_samples,
                When::BeforeRest,
                0,
                origin,
                prosody.energy,
                &mut nonfinite,
            );
            samples += meta.samples;
            ttfa = started.elapsed();
            steps.push(Step::Chunk);
            on_chunk(&buf[..meta.samples], &meta);
            chunks.push(meta);
        }

        let plan_rest_at = Instant::now();
        let (ipa_rest, end) = if rest.is_empty() {
            (String::new(), first_plan.end)
        } else {
            let rest_phrases = self.g2p.to_phrases(&rest);
            let t0 = continuation_t0(&first, first_plan.end, &first_phrases);
            let rest_plan = plan_from(&rest_phrases, self.body, prosody, t0, f0);
            self.voice.schedule(&rest_plan.gestures);
            (show_phrases(&rest_phrases), rest_plan.end)
        };
        let plan_rest_us = if rest.is_empty() {
            0
        } else {
            plan_rest_at.elapsed().as_micros() as u64
        };
        if !rest.is_empty() {
            steps.push(Step::PlanRest);
        }

        let stop = end + TAIL_S;
        let mut index = 1u32;
        loop {
            let left = samples_until(self.voice.clock, stop, self.voice.fs_out);
            if left == 0 {
                break;
            }
            let n = left.min(self.chunk_samples);
            let meta = self.render_chunk(
                &mut buf,
                n,
                When::AfterRest,
                index,
                origin,
                prosody.energy,
                &mut nonfinite,
            );
            samples += meta.samples;
            steps.push(Step::Chunk);
            on_chunk(&buf[..meta.samples], &meta);
            chunks.push(meta);
            index += 1;
            if index > 10_000 {
                return Err("utterance exceeded 10000 chunks".into());
            }
        }

        Ok(SayReport {
            first_clause: first,
            rest,
            ipa_first,
            ipa_rest,
            prosody,
            f0_hz: f0,
            ttfa,
            plan_first_us,
            plan_rest_us,
            chunks,
            samples,
            nonfinite,
            steps,
            dict_loaded: self.dict_loaded,
        })
    }

    fn render_chunk(
        &mut self,
        buf: &mut [f32],
        n: usize,
        when: When,
        index: u32,
        origin: f64,
        energy: f64,
        nonfinite: &mut u64,
    ) -> ChunkMeta {
        let t0_s = self.voice.clock - origin;
        let started = Instant::now();
        let mut done = 0;
        while done < n {
            let step = (n - done).min(128);
            self.voice.render(&mut buf[done..done + step]);
            done += step;
        }
        self.voice.telemetry(&mut self.tele);
        let compute_us = started.elapsed().as_micros() as u64;
        let mut sum = 0.0f64;
        for sample in buf[..n].iter_mut() {
            if !sample.is_finite() {
                *sample = 0.0;
                *nonfinite += 1;
            } else if (energy - 1.0).abs() > 1.0e-6 {
                *sample *= energy as f32;
            }
            let x = f64::from(*sample);
            sum += x * x;
        }
        let mut artic = [0.0f32; N_ARTIC];
        for (i, value) in self.tele.artic.iter().take(N_ARTIC).enumerate() {
            artic[i] = *value;
        }
        ChunkMeta {
            index,
            samples: n,
            when,
            compute_us,
            t0_s,
            artic,
            f0_hz: self.tele.f0,
            velum: self.tele.velum_port,
            gate: self.tele.gate,
            clock_s: self.tele.clock,
            rms: if n == 0 { 0.0 } else { (sum / n as f64).sqrt() },
        }
    }
}

/// `chimera-cli` `text_f0`. Male 112 Hz, female 205 Hz, child 250 Hz.
pub fn text_f0(body: BodyName) -> f64 {
    match body {
        BodyName::Female => 205.0,
        BodyName::Child => 250.0,
        BodyName::Male => 112.0,
    }
}

pub fn artic_names() -> [&'static str; N_ARTIC] {
    ArticKey::NAMES
}

fn plan_at(phrases: &[Phrase], body: BodyName, prosody: Prosody, origin: f64, f0: f64) -> Plan {
    plan_lead(phrases, body, prosody, origin, f0, TEXT_LEAD_S)
}

fn plan_lead(
    phrases: &[Phrase],
    body: BodyName,
    prosody: Prosody,
    origin: f64,
    f0: f64,
    lead_s: f64,
) -> Plan {
    let t0 = origin + lead_s + f64::from(prosody.pre_pause_ms) / 1000.0;
    plan_from(phrases, body, prosody, t0, f0)
}

/// Punctuation on the first clause keeps CHIMERA's pause before the rest.
/// A cut in the middle of a sentence does not insert the 0.3 s end-of-text pause.
fn continuation_t0(first: &str, plan_end: f64, phrases: &[Phrase]) -> f64 {
    let punct = first
        .chars()
        .rev()
        .find(|c| !c.is_whitespace())
        .is_some_and(|c| matches!(c, '.' | ',' | '!' | '?' | ';' | ':'));
    if punct {
        plan_end + phrases.last().map(|phrase| phrase.pause).unwrap_or(0.0)
    } else {
        plan_end
    }
}

fn plan_from(phrases: &[Phrase], body: BodyName, prosody: Prosody, t0: f64, f0: f64) -> Plan {
    let inputs: Vec<PhraseInput> = phrases
        .iter()
        .map(|phrase| PhraseInput {
            segments: phrase.segments.clone(),
            intonation: Some(phrase.intonation),
            pause: Some(phrase.pause),
        })
        .collect();
    plan_phrases(
        &inputs,
        &PlanOptions {
            body: body.into(),
            t0,
            rate: Some(prosody.rate),
            f0: Some(f0),
            ..PlanOptions::default()
        },
    )
}

fn show_phrases(phrases: &[Phrase]) -> String {
    phrases
        .iter()
        .map(|phrase| {
            let mut s = String::new();
            for seg in &phrase.segments {
                if seg.stress == Some(1) {
                    s.push('ˈ');
                }
                s.push_str(&seg.ipa);
            }
            if phrase.intonation == chimera::phonetics::Intonation::Question {
                s.push('?');
            }
            s
        })
        .collect::<Vec<_>>()
        .join(" | ")
}

fn samples_until(clock: f64, stop: f64, rate: f64) -> usize {
    let left = stop - clock;
    if left <= 0.0 {
        return 0;
    }
    let n = js_round(left * rate);
    if n <= 0.0 {
        0
    } else {
        n as usize
    }
}

fn chunk_len(rate: f64) -> usize {
    let n = (rate * f64::from(CHUNK_MS) / 1000.0).round();
    if n < 1.0 {
        1
    } else {
        n as usize
    }
}

/// Gunzip, or plain UTF-8 if the bytes are not gzip.
pub fn decode_dict(bytes: &[u8]) -> Result<String, String> {
    if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
        let mut text = String::new();
        flate2::read::GzDecoder::new(bytes)
            .read_to_string(&mut text)
            .map_err(|err| format!("cmudict gzip: {err}"))?;
        return Ok(text);
    }
    String::from_utf8(bytes.to_vec()).map_err(|err| format!("cmudict utf-8: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mood::Prosody;

    #[test]
    fn rest_is_planned_after_the_first_chunk() {
        let mut speaker = Speaker::warmup(None, BodyName::Male).unwrap();
        let report = speaker
            .say(BENCH_SENTENCES[0], Prosody::NEUTRAL, true, |_pcm, _meta| {})
            .unwrap();
        assert_eq!(report.first_clause, "The kettle");
        assert_eq!(report.rest, "is on the stove.");
        let chunk = report.steps.iter().position(|s| *s == Step::Chunk).unwrap();
        let rest = report
            .steps
            .iter()
            .position(|s| *s == Step::PlanRest)
            .unwrap();
        assert!(chunk < rest, "steps: {:?}", report.steps);
        assert_eq!(report.chunks[0].when, When::BeforeRest);
        assert_eq!(report.chunks[0].samples, CHUNK_SAMPLES);
        assert!(report.ttfa.as_millis() < 5_000, "ttfa {:?}", report.ttfa);
        assert_eq!(report.nonfinite, 0);
        assert!(!report.ipa_first.is_empty());
        assert!(!report.ipa_rest.is_empty());
    }

    #[test]
    fn a_pulled_16k_chunk_is_one_duplex_frame_and_cancel_drops_it() {
        let mut speaker = Speaker::duplex(None).unwrap();
        assert_eq!(speaker.chunk_samples(), 1_280);
        speaker
            .start_at("The kettle", Prosody::NEUTRAL, DUPLEX_LEAD_S)
            .unwrap();
        let first = speaker.next_chunk(None).unwrap();
        assert_eq!(first.len(), 1_280);
        assert!(first.iter().all(|s| s.is_finite()));
        assert!(
            first.iter().any(|s| s.abs() > 1.0e-4),
            "first 80 ms of The kettle was silent"
        );
        let rest = speaker.next_chunk(Some("is on the hob.")).unwrap();
        assert!(rest.iter().any(|s| s.abs() > 1.0e-4));
        assert!(speaker.speech_open());
        speaker.cancel_speech();
        assert!(!speaker.speech_open());
        let gone = speaker.next_chunk(None).unwrap();
        assert!(gone.iter().all(|s| *s == 0.0));
    }
}
