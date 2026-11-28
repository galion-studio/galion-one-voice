// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs

//! Energy on the mic moves `vad` and `dot`. Words come from a typed line or
//! from a scripted test ear. The unwired ear does not invent a transcript.
//! A turn is spoken only when [`crate::reply::may_speak_piper`] is true.
//! The mouth audio here is a hold tone at 24 kHz, not Piper.

use std::sync::Arc;
use std::time::Instant;

use crate::audio::{self, hold_tone, rms, MIC_RATE, SPEAKER_RATE};
use crate::protocol::{dot_json, error_json, turn_json, vad_json};
use crate::reply::{may_speak_piper, Pad, ReplyEngine, UnlinkedBrain};

/// One piece of a spoken reply, produced before the rest of the utterance.
#[derive(Debug)]
pub(crate) enum FeedMsg {
    /// One speaker slice. Full slices are 80 ms. A short tail is kept.
    Slice(Vec<i16>),
    /// One JSON text frame for the socket. The native mouth uses this for
    /// the clause it is speaking. There is no PCM in the frame.
    Text(String),
    End,
    Failed(String),
}

/// Slices the mouth has already produced. The receiver is read while later
/// sentences are still being synthesised.
pub struct AudioFeed {
    pub(crate) rx: tokio::sync::mpsc::UnboundedReceiver<FeedMsg>,
}

impl std::fmt::Debug for AudioFeed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AudioFeed")
    }
}

const SPEECH_RMS: f32 = 0.02;
const START_FRAMES: u32 = 2;
/// 32 × 20 ms = 640 ms. Eight frames (160 ms) cut one question into two turns.
const END_FRAMES: u32 = 32;
const MAX_CARRY: usize = 48_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipeInfo {
    pub ear: &'static str,
    pub mouth: &'static str,
    /// `ljspeech` for stock Piper, `s711` when that mouth is selected, `none` for a hold tone.
    pub voice: &'static str,
    /// Why the clone is or is not the mouth. Not a timing measurement.
    pub clone_status: &'static str,
    /// `cpu` unless the caller opted into the clone worker.
    pub mouth_device: &'static str,
    pub mind: String,
    pub vad_backend: &'static str,
    pub vad_ready: bool,
    /// Clauses loaded for mind `horbm`. Zero when this pipe has no card brain.
    pub knowledge_cards: usize,
    /// Directory those clauses were read from. Empty when none was opened.
    pub knowledge_dir: String,
    /// `on (...)` or `off (...)`. Why the ear is or is not Vosk.
    pub asr_detail: String,
    /// `on` when this pipe's mouth is Matcha and the files opened, else `off`.
    pub matcha: String,
    /// Why Matcha is or is not the mouth.
    pub matcha_detail: String,
    /// `on` when this pipe runs the duplex barge gate.
    pub barge_in: String,
    /// Why barge-in is or is not armed.
    pub barge_in_detail: String,
}

impl PipeInfo {
    pub(crate) fn with_voice_flags(
        mut self,
        mouth: &str,
        barge_on: bool,
        barge_off_why: &str,
        asr_detail: String,
    ) -> Self {
        let flags = crate::optional::flags(mouth, barge_on, barge_off_why, asr_detail);
        self.asr_detail = flags.asr_detail;
        self.matcha = flags.matcha;
        self.matcha_detail = flags.matcha_detail;
        self.barge_in = flags.barge_in;
        self.barge_in_detail = flags.barge_in_detail;
        self
    }
}

#[derive(Debug)]
pub struct TurnProduct {
    pub events: Vec<String>,
    pub pcm: Vec<i16>,
    pub rate: u32,
    pub reply: String,
    /// Set when audio arrives slice by slice. `pcm` stays empty until
    /// [`TurnProduct::drain_audio`].
    pub(crate) feed: Option<AudioFeed>,
    /// Duplex keeps the socket pace and does not mark the dot idle.
    pub(crate) append: bool,
    /// Drop speaker audio queued on this socket before the new slices.
    pub(crate) cut: bool,
}

impl TurnProduct {
    pub(crate) fn events(events: Vec<String>) -> Self {
        Self {
            events,
            pcm: Vec::new(),
            rate: SPEAKER_RATE,
            reply: String::new(),
            feed: None,
            append: false,
            cut: false,
        }
    }

    /// Block until the mouth finishes and fold every slice into `pcm`.
    /// The websocket path does not call this: it forwards each slice as it arrives.
    pub(crate) fn drain_audio(&mut self) {
        let Some(feed) = self.feed.take() else {
            return;
        };
        let mut rx = feed.rx;
        while let Some(msg) = rx.blocking_recv() {
            match msg {
                FeedMsg::Slice(samples) => self.pcm.extend(samples),
                FeedMsg::Text(line) => self.events.push(line),
                FeedMsg::End => break,
                FeedMsg::Failed(code) => {
                    self.events.push(error_json(&code));
                    self.pcm.clear();
                    break;
                }
            }
        }
    }
}

/// What one mic frame did. The brain has not run for [`MicStep::Pending`].
#[derive(Debug)]
pub enum MicStep {
    /// Meters, gate events, and dot. The take is still open.
    Product(TurnProduct),
    /// The take closed. [`Pipeline::finish_take`] runs the brain.
    Pending(ClosedTake),
}

/// A closed take the frame step did not send to the brain.
///
/// `text` is the heard line when the ear is already scripted. `pcm` is the
/// 16 kHz utterance when recognition is still to do. The other is empty.
#[derive(Debug)]
pub struct ClosedTake {
    pub(crate) events: Vec<String>,
    pub(crate) t_ms: u64,
    pub(crate) text: String,
    pub(crate) pcm: Vec<i16>,
}

impl ClosedTake {
    pub(crate) fn line(events: Vec<String>, text: String, t_ms: u64) -> Self {
        Self {
            events,
            t_ms,
            text,
            pcm: Vec::new(),
        }
    }

    pub(crate) fn speech(events: Vec<String>, pcm: Vec<i16>, t_ms: u64) -> Self {
        Self {
            events,
            t_ms,
            text: String::new(),
            pcm,
        }
    }
}

pub trait Pipeline: Send {
    /// Frame step and, when a take closes, the brain. Callers already off
    /// the worker (a test, `commit_pcm`) use this. The socket uses
    /// [`Pipeline::step_mic`] and [`Pipeline::finish_take`] instead, so a
    /// frame does not run the brain.
    fn push_mic(&mut self, pcm: &[i16], rate: u32, t_ms: u64) -> TurnProduct;
    /// Cheap frame step. [`MicStep::Product`] is meters and gate events.
    /// [`MicStep::Pending`] means the take closed and the brain has not run.
    ///
    /// The default calls [`Pipeline::push_mic`], so a pipe that does not
    /// split the turn still compiles. That call includes the brain. A pipe
    /// that can close a take overrides this and [`Pipeline::finish_take`].
    /// On a frame that leaves the take open, the override adds no allocation,
    /// lock, or I/O beyond the gate step it already ran.
    fn step_mic(&mut self, pcm: &[i16], rate: u32, t_ms: u64) -> MicStep {
        MicStep::Product(self.push_mic(pcm, rate, t_ms))
    }
    /// Brain turn for a take [`Pipeline::step_mic`] closed. The default
    /// returns the gate events and does not call a brain.
    fn finish_take(&mut self, take: ClosedTake) -> TurnProduct {
        TurnProduct::events(take.events)
    }
    fn push_text(&mut self, text: &str, t_ms: u64) -> TurnProduct;
    /// One finished take. The default ear still needs a quiet tail to close.
    fn commit_pcm(&mut self, pcm: &[i16], rate: u32, t_ms: u64) -> TurnProduct {
        let mut product = self.push_mic(pcm, rate, t_ms);
        if !product.pcm.is_empty()
            || product
                .events
                .iter()
                .any(|e| e.contains("\"type\":\"error\""))
        {
            return product;
        }
        let quiet = vec![0i16; audio::samples_per_frame(rate, 20).max(1)];
        for i in 0..END_FRAMES {
            let next = self.push_mic(&quiet, rate, t_ms.saturating_add(u64::from(i) * 20));
            if product.reply.is_empty() {
                product.reply = next.reply.clone();
            }
            product.events.extend(next.events);
            if !next.pcm.is_empty() {
                product.pcm = next.pcm;
                product.rate = next.rate;
                product.reply = next.reply;
            }
        }
        product
    }
    fn stop(&mut self);
    /// The streamed utterance has ended or been dropped.
    fn utterance_done(&mut self) {}
    fn tick_mood(&mut self) -> (Pad, &'static str);
    /// One idle thought, already JSON. `None` when this pipe has no inner life
    /// or the quiet interval has not elapsed. The mouth does not speak it.
    fn poll_inner(&mut self) -> Option<String> {
        None
    }
    /// Persona id loaded by the brain. Empty when this pipe has no brain.
    fn persona_id(&self) -> String {
        String::new()
    }
    fn phase(&self) -> &'static str;
    fn level(&self) -> f32;
    fn info(&self) -> PipeInfo;
}

#[derive(Debug, Clone)]
enum Ear {
    Unwired,
    Scripted(String),
}

struct Vad {
    carry: Vec<i16>,
    rate: u32,
    speech_run: u32,
    silence_run: u32,
    in_speech: bool,
    level: f32,
}

impl Vad {
    fn new() -> Self {
        Self {
            carry: Vec::new(),
            rate: MIC_RATE,
            speech_run: 0,
            silence_run: 0,
            in_speech: false,
            level: 0.0,
        }
    }

    fn reset(&mut self) {
        self.carry.clear();
        self.speech_run = 0;
        self.silence_run = 0;
        self.in_speech = false;
        self.level = 0.0;
    }
}

enum VadEvent {
    None,
    Started,
    Ended,
}

pub struct FakePipeline<R> {
    reply: R,
    ear: Ear,
    vad: Vad,
    phase: &'static str,
}

impl FakePipeline<UnlinkedBrain> {
    pub fn unlinked() -> Self {
        Self::new(UnlinkedBrain, Ear::Unwired)
    }
}

impl<R: ReplyEngine> FakePipeline<R> {
    pub fn scripted(line: impl Into<String>, reply: R) -> Self {
        Self::new(reply, Ear::Scripted(line.into()))
    }

    fn new(reply: R, ear: Ear) -> Self {
        Self {
            reply,
            ear,
            vad: Vad::new(),
            phase: "idle",
        }
    }

    fn on_frame(&mut self, frame: &[i16]) -> VadEvent {
        let level = rms(frame);
        self.vad.level = level.clamp(0.0, 1.0);
        let hot = level >= SPEECH_RMS;
        if hot {
            self.vad.silence_run = 0;
            self.vad.speech_run = self.vad.speech_run.saturating_add(1);
            if !self.vad.in_speech && self.vad.speech_run >= START_FRAMES {
                self.vad.in_speech = true;
                return VadEvent::Started;
            }
        } else {
            self.vad.speech_run = 0;
            if self.vad.in_speech {
                self.vad.silence_run = self.vad.silence_run.saturating_add(1);
                if self.vad.silence_run >= END_FRAMES {
                    self.vad.in_speech = false;
                    self.vad.silence_run = 0;
                    return VadEvent::Ended;
                }
            }
        }
        VadEvent::None
    }

    fn speak(&mut self, text: &str) -> TurnProduct {
        let text = text.trim();
        if text.is_empty() {
            self.phase = "idle";
            return TurnProduct::events(vec![
                error_json("empty-text"),
                dot_json("idle", self.vad.level),
            ]);
        }
        let started = Instant::now();
        match self.reply.turn(text) {
            Err(code) => {
                self.phase = "idle";
                TurnProduct::events(vec![error_json(&code), dot_json("idle", self.vad.level)])
            }
            Ok(mut out) => {
                if out.took_us == 0 {
                    out.took_us = u32::try_from(started.elapsed().as_micros()).unwrap_or(u32::MAX);
                }
                out.mood = out.mood.finite_or_resting();
                let reply = out.reply.clone();
                let mut events = vec![turn_json(&out)];
                let pcm = if may_speak_piper(&out.reply, out.violations) {
                    self.phase = "speaking";
                    events.push(dot_json("speaking", self.vad.level));
                    hold_tone(out.mood.valence)
                } else {
                    self.phase = "idle";
                    events.push(dot_json("idle", self.vad.level));
                    Vec::new()
                };
                TurnProduct {
                    events,
                    pcm,
                    rate: SPEAKER_RATE,
                    reply,
                    feed: None,
                    append: false,
                    cut: false,
                }
            }
        }
    }
}

impl<R: ReplyEngine> Pipeline for FakePipeline<R> {
    fn push_mic(&mut self, pcm: &[i16], rate: u32, t_ms: u64) -> TurnProduct {
        match self.step_mic(pcm, rate, t_ms) {
            MicStep::Product(product) => product,
            MicStep::Pending(take) => self.finish_take(take),
        }
    }

    fn step_mic(&mut self, pcm: &[i16], rate: u32, t_ms: u64) -> MicStep {
        if rate != 16_000 && rate != 24_000 {
            return MicStep::Product(TurnProduct::events(vec![error_json("bad-rate")]));
        }
        if self.vad.rate != rate {
            self.vad.carry.clear();
            self.vad.rate = rate;
        }
        if pcm.len() > MAX_CARRY {
            self.vad.reset();
            self.phase = "idle";
            return MicStep::Product(TurnProduct::events(vec![error_json("bad-frame")]));
        }
        self.vad.carry.extend_from_slice(pcm);
        if self.vad.carry.len() > MAX_CARRY {
            self.vad.reset();
            self.phase = "idle";
            return MicStep::Product(TurnProduct::events(vec![error_json("bad-frame")]));
        }
        let frame_n = audio::samples_per_frame(rate, 20);
        let mut events = Vec::new();
        let mut ended = false;
        while frame_n > 0 && self.vad.carry.len() >= frame_n {
            let frame: Vec<i16> = self.vad.carry.drain(..frame_n).collect();
            match self.on_frame(&frame) {
                VadEvent::Started => {
                    self.phase = "listening";
                    events.push(vad_json("start", t_ms));
                    events.push(dot_json("listening", self.vad.level));
                }
                VadEvent::Ended => ended = true,
                VadEvent::None => {}
            }
        }
        if !ended {
            return MicStep::Product(TurnProduct::events(events));
        }
        events.push(vad_json("end", t_ms));
        let text = match &self.ear {
            Ear::Unwired => String::new(),
            Ear::Scripted(line) => line.clone(),
        };
        if text.is_empty() {
            self.phase = "idle";
            events.push(dot_json("idle", self.vad.level));
            return MicStep::Product(TurnProduct::events(events));
        }
        MicStep::Pending(ClosedTake::line(events, text, t_ms))
    }

    fn finish_take(&mut self, take: ClosedTake) -> TurnProduct {
        let ClosedTake {
            mut events, text, ..
        } = take;
        let mut produced = self.speak(&text);
        events.append(&mut produced.events);
        produced.events = events;
        produced
    }

    fn push_text(&mut self, text: &str, _t_ms: u64) -> TurnProduct {
        self.speak(text)
    }

    fn stop(&mut self) {
        self.vad.reset();
        self.phase = "idle";
    }

    fn tick_mood(&mut self) -> (Pad, &'static str) {
        match self.reply.tick() {
            Some(pad) => (pad.finite_or_resting(), "brain"),
            None => (Pad::RESTING, "resting"),
        }
    }

    fn phase(&self) -> &'static str {
        self.phase
    }

    fn level(&self) -> f32 {
        self.vad.level
    }

    fn info(&self) -> PipeInfo {
        let ear = match self.ear {
            Ear::Unwired => "unwired",
            Ear::Scripted(_) => "scripted",
        };
        PipeInfo {
            ear,
            mouth: "hold",
            voice: "none",
            clone_status: "off",
            mouth_device: "cpu",
            mind: self.reply.name().to_string(),
            vad_backend: "energy",
            vad_ready: true,
            knowledge_cards: 0,
            knowledge_dir: String::new(),
            asr_detail: String::new(),
            matcha: String::new(),
            matcha_detail: String::new(),
            barge_in: String::new(),
            barge_in_detail: String::new(),
        }
        .with_voice_flags(
            "hold",
            false,
            "half-duplex path; the duplex barge gate is not running",
            "off (scripted ear)".into(),
        )
    }
}

pub fn unlinked_factory() -> Arc<dyn Fn() -> Box<dyn Pipeline> + Send + Sync> {
    Arc::new(|| Box::new(FakePipeline::unlinked()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reply::{Pad, ReplyEngine, TurnOut};

    struct Fixed;

    impl ReplyEngine for Fixed {
        fn name(&self) -> &str {
            "fixed"
        }
        fn turn(&mut self, _heard: &str) -> Result<TurnOut, String> {
            Ok(TurnOut {
                reply: "The fence is loose.".into(),
                intent_json: "null".into(),
                arm_json: "null".into(),
                propensity: 0.4,
                evidence: vec!["card:fixture".into()],
                sources: vec!["fixture".into()],
                violations: 0,
                lookup_us: 7,
                took_us: 3,
                mood: Pad::RESTING,
                empathy_e: 0.0,
                prosody_rate: 1.0,
                prosody_energy: 1.0,
                prosody_pitch_st: 0.0,
                prosody_pause_ms: 0.0,
                first_clause: String::new(),
                rest: String::new(),
            })
        }
    }

    fn loud() -> Vec<i16> {
        vec![8000; 320]
    }
    fn quiet() -> Vec<i16> {
        vec![0; 320]
    }

    #[test]
    fn scripted_ear_speaks_without_claiming_recognition() {
        let mut pipe = FakePipeline::scripted("hello from the mic", Fixed);
        assert!(pipe.push_mic(&loud(), 16_000, 0).pcm.is_empty());
        let started = pipe.push_mic(&loud(), 16_000, 20);
        assert!(started
            .events
            .iter()
            .any(|e| e.contains("\"type\":\"vad\"") && e.contains("start")));
        let mut last = TurnProduct::events(vec![]);
        for _ in 0..END_FRAMES {
            last = pipe.push_mic(&quiet(), 16_000, 40);
        }
        assert!(!last.pcm.is_empty());
        assert_eq!(last.rate, SPEAKER_RATE);
        assert!(last.events.iter().any(|e| e.contains("\"type\":\"turn\"")));
        assert!(last
            .events
            .iter()
            .any(|e| e.contains("The fence is loose.")));
        assert!(last
            .events
            .iter()
            .all(|e| !e.contains("\"type\":\"final\"")));
        let (pad, source) = pipe.tick_mood();
        assert_eq!(source, "resting");
        assert_eq!(pad, Pad::RESTING);
    }

    #[test]
    fn a_160_ms_pause_does_not_end_the_turn() {
        let mut pipe = FakePipeline::scripted("hello from the mic", Fixed);
        pipe.push_mic(&loud(), 16_000, 0);
        pipe.push_mic(&loud(), 16_000, 20);
        for _ in 0..8 {
            let mid = pipe.push_mic(&quiet(), 16_000, 40);
            assert!(mid.pcm.is_empty());
            assert!(mid.events.iter().all(|e| !e.contains("\"event\":\"end\"")));
        }
        assert_eq!(pipe.phase(), "listening");
    }

    #[test]
    fn unwired_endpoint_does_not_call_the_brain() {
        let mut pipe = FakePipeline::unlinked();
        pipe.push_mic(&loud(), 16_000, 0);
        pipe.push_mic(&loud(), 16_000, 20);
        let mut last = TurnProduct::events(vec![]);
        for _ in 0..END_FRAMES {
            last = pipe.push_mic(&quiet(), 16_000, 40);
        }
        assert!(last.pcm.is_empty());
        assert!(last.events.iter().all(|e| !e.contains("brain-unlinked")));
        assert!(last.events.iter().any(|e| e.contains("\"event\":\"end\"")));
    }

    #[test]
    fn unlinked_text_is_an_error_code() {
        let mut pipe = FakePipeline::unlinked();
        let out = pipe.push_text("hello", 0);
        assert!(out.pcm.is_empty());
        assert!(out.events.iter().any(|e| e.contains("brain-unlinked")));
        assert!(out.events.iter().all(|e| !e.contains("hello")));
    }
}
