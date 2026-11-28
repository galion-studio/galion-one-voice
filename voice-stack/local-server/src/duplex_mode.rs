// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Duplex mic path. One 80 ms tick of `horbm-duplex-poc` per 1 280 samples.
//!
//! The conversational prefix index, when `GALION_PREFIX_INDEX` points at a
//! built `prefix.fst`, is read on every partial. It supplies P(end of turn)
//! and a next-word completion. The completion is a draft query only and is
//! never spoken. `replies.fst` is not loaded. The spoken line is
//! [`crate::brain::HorbmMind::turn_heard`]: an exact Galion phrasebook line,
//! else a confident knowledge card, else exactly `I don't know.`.
//! A missing prefix index stays off.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use horbm_duplex_poc::{
    open_mouth, AnswerLine, DraftCard, Duplex, Event, MouthKind, Partials, PrefixHint,
    VoskPartials, FRAME_SAMPLES,
};

use crate::audio::{self, SPEAKER_RATE};
use crate::brain::HorbmMind;
use crate::host::HostSession;
use crate::pipeline::{PipeInfo, Pipeline, TurnProduct};
use crate::protocol::{self, dot_json, error_json, turn_json};
use crate::reply::{Pad, ReplyEngine};

/// Same threshold the prefix hook used on the laptop patch. P(end) at or
/// above this, after the finished quiet, yields. It also starts a prerender
/// once the partial has two words.
const EOT_P: f64 = 0.5;

enum Ear {
    Vosk(VoskPartials),
    Silent,
}

impl Partials for Ear {
    fn push_frame(&mut self, pcm: &[i16], t_ms: u64) -> String {
        match self {
            Ear::Vosk(ear) => ear.push_frame(pcm, t_ms),
            Ear::Silent => String::new(),
        }
    }

    fn finish_utterance(&mut self) -> String {
        match self {
            Ear::Vosk(ear) => ear.finish_utterance(),
            Ear::Silent => String::new(),
        }
    }

    fn reset(&mut self) {
        if let Ear::Vosk(ear) = self {
            ear.reset();
        }
    }
}

struct Note {
    partial: String,
    guess: String,
    p_end: f64,
    eot: bool,
    card: Option<String>,
    dirty: bool,
}

impl Note {
    fn blank() -> Self {
        Self {
            partial: String::new(),
            guess: String::new(),
            p_end: 0.0,
            eot: false,
            card: None,
            dirty: false,
        }
    }
}

enum Kind {
    Audio {
        pcm: Vec<i16>,
        rate: u32,
    },
    /// One finished HTTP take. The shared recognizer must not keep the last line.
    BeginTake,
    EndTake,
    Stop,
}

struct Job {
    kind: Kind,
    back: Sender<TickOut>,
}

struct TickOut {
    product: TurnProduct,
    phase: &'static str,
    level: f32,
}

struct Booted {
    ear_name: &'static str,
    jobs: Sender<Job>,
}

pub struct DuplexPipeline {
    jobs: Option<Sender<Job>>,
    join: Option<JoinHandle<()>>,
    err: Option<String>,
    phase: &'static str,
    level: f32,
    ear_name: &'static str,
    mouth_name: &'static str,
    mind: Arc<Mutex<HorbmMind>>,
    host: Option<Arc<HostSession>>,
}

/// Loaded index plus the on/off line `/health` prints.
pub struct Loaded<T> {
    pub value: Option<T>,
    pub gate: crate::optional::Gate,
}

pub fn load_prefix() -> Loaded<Arc<horbm_prefix::PrefixIndex>> {
    let found = crate::optional::find_prefix();
    let Some(path) = found.path.clone() else {
        eprintln!("prefix-index: off ({})", found.reason);
        return Loaded {
            value: None,
            gate: found,
        };
    };
    let dir = index_dir(&path);
    match horbm_prefix::PrefixIndex::load(&dir) {
        Ok(index) => {
            let reason = format!("loaded {}", dir.join("prefix.fst").display());
            eprintln!("prefix-index: {reason} (partials only; not a reply table)");
            Loaded {
                value: Some(Arc::new(index)),
                gate: crate::optional::Gate {
                    state: "on",
                    reason,
                    path: Some(dir),
                },
            }
        }
        Err(err) => {
            eprintln!("prefix-index: off ({err})");
            Loaded {
                value: None,
                gate: crate::optional::Gate {
                    state: "off",
                    reason: err,
                    path: None,
                },
            }
        }
    }
}

/// The reply pack is not a mouth. This does not open `replies.fst`.
pub fn load_replies() -> Loaded<Arc<horbm_prefix::PrefixReplies>> {
    let gate = crate::optional::find_replies();
    eprintln!("convo-replies: {}", gate.reason);
    Loaded { value: None, gate }
}

fn index_dir(path: &Path) -> PathBuf {
    if path.is_dir() {
        return path.to_path_buf();
    }
    if path.file_name().and_then(|name| name.to_str()) == Some("prefix.fst") {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                return parent.to_path_buf();
            }
        }
    }
    path.to_path_buf()
}

pub fn duplex_factory(
    host: Arc<HostSession>,
    mouth: MouthKind,
    prefix: Option<Arc<horbm_prefix::PrefixIndex>>,
) -> Arc<dyn Fn() -> Box<dyn Pipeline> + Send + Sync> {
    Arc::new(move || {
        Box::new(DuplexPipeline::open(
            Arc::clone(&host),
            mouth,
            prefix.clone(),
        ))
    })
}

impl DuplexPipeline {
    fn open(
        host: Arc<HostSession>,
        mouth: MouthKind,
        prefix: Option<Arc<horbm_prefix::PrefixIndex>>,
    ) -> Self {
        let mind = host.mind();
        let (boot_tx, boot_rx) = mpsc::channel();
        let host_thread = Arc::clone(&host);
        let join = thread::Builder::new()
            .name("horbm-duplex".into())
            .spawn(move || thread_main(mouth, prefix, host_thread, boot_tx))
            .ok();
        let booted = join.as_ref().and_then(|_| recv_boot(&boot_rx));
        match (join, booted) {
            (Some(join), Some(Ok(booted))) => Self {
                jobs: Some(booted.jobs),
                join: Some(join),
                err: None,
                phase: "idle",
                level: 0.0,
                ear_name: booted.ear_name,
                mouth_name: mouth.name(),
                mind,
                host: Some(host),
            },
            (Some(join), Some(Err(err))) => {
                eprintln!("duplex: {err}");
                Self {
                    jobs: None,
                    join: Some(join),
                    err: Some(err),
                    phase: "idle",
                    level: 0.0,
                    ear_name: "silent",
                    mouth_name: mouth.name(),
                    mind,
                    host: Some(host),
                }
            }
            (Some(join), None) => Self {
                jobs: None,
                join: Some(join),
                err: Some("duplex-boot-timeout".into()),
                phase: "idle",
                level: 0.0,
                ear_name: "silent",
                mouth_name: mouth.name(),
                mind,
                host: Some(host),
            },
            _ => Self {
                jobs: None,
                join: None,
                err: Some("duplex-thread".into()),
                phase: "idle",
                level: 0.0,
                ear_name: "silent",
                mouth_name: mouth.name(),
                mind,
                host: Some(host),
            },
        }
    }

    /// One posted wav. Silence after the samples closes a sentence that
    /// ended on a voiced frame. 36 × 20 ms is 720 ms, one frame past the
    /// 640 ms sentence pause.
    fn http_take(&mut self, pcm: &[i16], rate: u32, t_ms: u64) -> TurnProduct {
        let mut product = self.push_mic(pcm, rate, t_ms);
        if product
            .events
            .iter()
            .any(|event| event.contains("\"type\":\"error\""))
        {
            return product;
        }
        let n = audio::samples_per_frame(rate, 20).max(1);
        let quiet = vec![0i16; n];
        for i in 0u64..36 {
            let next = self.push_mic(&quiet, rate, t_ms.saturating_add(i * 20));
            if product.reply.is_empty() {
                product.reply = next.reply.clone();
            }
            product.events.extend(next.events);
            if !next.pcm.is_empty() {
                if product.pcm.is_empty() {
                    product.pcm = next.pcm;
                    product.rate = next.rate;
                } else {
                    product.pcm.extend(next.pcm);
                }
                product.rate = next.rate;
                if !next.reply.is_empty() {
                    product.reply = next.reply;
                }
            }
            if next.cut {
                product.cut = true;
                product.pcm.clear();
            }
        }
        product
    }

    fn exchange(&mut self, kind: Kind) -> Result<TickOut, String> {
        if let Some(err) = &self.err {
            return Err(err.clone());
        }
        let Some(jobs) = &self.jobs else {
            return Err("duplex-stopped".into());
        };
        let (back_tx, back_rx) = mpsc::channel();
        jobs.send(Job {
            kind,
            back: back_tx,
        })
        .map_err(|_| "duplex-stopped".to_string())?;
        recv_tick(&back_rx)
    }
}

impl Drop for DuplexPipeline {
    fn drop(&mut self) {
        self.jobs.take();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

fn recv_boot(rx: &Receiver<Result<Booted, String>>) -> Option<Result<Booted, String>> {
    let wait = || rx.recv_timeout(Duration::from_secs(120));
    let result = if tokio::runtime::Handle::try_current().is_ok() {
        tokio::task::block_in_place(wait)
    } else {
        wait()
    };
    result.ok()
}

fn recv_tick(rx: &Receiver<TickOut>) -> Result<TickOut, String> {
    let wait = || rx.recv_timeout(Duration::from_secs(30));
    let result = if tokio::runtime::Handle::try_current().is_ok() {
        tokio::task::block_in_place(wait)
    } else {
        wait()
    };
    result.map_err(|_| "duplex-stopped".to_string())
}

fn thread_main(
    mouth_kind: MouthKind,
    prefix: Option<Arc<horbm_prefix::PrefixIndex>>,
    host: Arc<HostSession>,
    boot: Sender<Result<Booted, String>>,
) {
    let mouth = match open_mouth(mouth_kind, None) {
        Ok(mouth) => mouth,
        Err(err) => {
            let _ = boot.send(Err(err));
            return;
        }
    };
    horbm_duplex_poc::cap_blas_threads();
    let (ear, ear_name) = open_ear();
    let mind = host.mind();
    let mut duplex = Duplex::new(mouth, ear, horbm_duplex_poc::PrefixIndex::build(Vec::new()));
    duplex.set_cut(mouth_kind.cut());
    duplex.set_finish(true);
    let sentence_ms = crate::optional::sentence_pause_ms();
    duplex.set_sentence_ms(sentence_ms);
    eprintln!("duplex: sentence pause {sentence_ms} ms");
    let note = Arc::new(Mutex::new(Note::blank()));
    let last_turn = Arc::new(Mutex::new(None));
    let ear_point = Arc::new(Mutex::new(None));
    let mut prosody = horbm_ear::Ear::from_process_env();
    wire_brain(
        &mut duplex,
        Arc::clone(&mind),
        Arc::clone(&host),
        prefix,
        Arc::clone(&note),
        Arc::clone(&last_turn),
        Arc::clone(&ear_point),
    );
    let (job_tx, job_rx) = mpsc::channel();
    if boot
        .send(Ok(Booted {
            ear_name,
            jobs: job_tx,
        }))
        .is_err()
    {
        return;
    }
    let mut carry = Vec::new();
    let mut seen = 0usize;
    let mut phase: &'static str = "idle";
    let mut reply_open = false;
    while let Ok(job) = job_rx.recv() {
        let out = match job.kind {
            Kind::BeginTake => {
                carry.clear();
                duplex.begin_take();
                phase = "listening";
                TickOut {
                    product: TurnProduct::events(Vec::new()),
                    phase,
                    level: 0.0,
                }
            }
            Kind::EndTake => {
                duplex.end_take();
                TickOut {
                    product: TurnProduct::events(Vec::new()),
                    phase,
                    level: 0.0,
                }
            }
            Kind::Stop => {
                duplex.halt();
                phase = "idle";
                seen = duplex.events().len();
                TickOut {
                    product: TurnProduct {
                        events: vec![dot_json("idle", 0.0)],
                        pcm: Vec::new(),
                        rate: SPEAKER_RATE,
                        reply: String::new(),
                        feed: None,
                        append: true,
                        cut: true,
                    },
                    phase,
                    level: 0.0,
                }
            }
            Kind::Audio { pcm, rate } => {
                let level = audio::rms(&pcm);
                match audio_in(&pcm, rate) {
                    Err(code) => TickOut {
                        product: quiet_error(&code),
                        phase,
                        level,
                    },
                    Ok(samples) => {
                        carry.extend(samples);
                        let mut pcm24 = Vec::new();
                        let mut events = Vec::new();
                        let mut reply = String::new();
                        let mut cut = false;
                        while carry.len() >= FRAME_SAMPLES {
                            let mut frame = [0i16; FRAME_SAMPLES];
                            frame.copy_from_slice(&carry[..FRAME_SAMPLES]);
                            carry.drain(..FRAME_SAMPLES);
                            if let Some(point) = listener_point(&mut prosody, &frame) {
                                *ear_point.lock().unwrap_or_else(|err| err.into_inner()) =
                                    Some(point);
                            }
                            let tick = match duplex.tick(&frame) {
                                Ok(tick) => tick,
                                Err(_) => break,
                            };
                            let fresh: Vec<Event> = duplex.events()[seen..].to_vec();
                            seen = duplex.events().len();
                            for event in &fresh {
                                events.push(wrap_event(event));
                                phase = phase_after(phase, event);
                                if let Event::SpeakStart { text, .. } = event {
                                    reply = text.clone();
                                    reply_open = true;
                                    if let Some(turn) = last_turn
                                        .lock()
                                        .unwrap_or_else(|err| err.into_inner())
                                        .clone()
                                    {
                                        events.push(turn_json(&turn));
                                    }
                                }
                                if matches!(event, Event::BargeIn { .. }) {
                                    cut = true;
                                    reply_open = false;
                                }
                            }
                            if cut {
                                pcm24.clear();
                            } else {
                                pcm24.extend(up_16_to_24(&tick.pcm));
                            }
                        }
                        if cut {
                            phase = "listening";
                        } else if !pcm24.is_empty() {
                            phase = "speaking";
                        } else if phase == "speaking" && !duplex.talking() {
                            phase = "listening";
                        }
                        if reply_open && !cut && !duplex.talking() && duplex.reply_settled() {
                            events.push(format!(
                                "{{\"schema\":\"{}\",\"type\":\"duplex\",\"event\":\"reply_done\",\"t_ms\":{}}}",
                                protocol::SCHEMA,
                                duplex.t_ms()
                            ));
                            reply_open = false;
                            phase = "listening";
                        }
                        log_note(&host, &note);
                        if phase != "idle" {
                            events.push(dot_json(phase, level));
                        }
                        TickOut {
                            product: TurnProduct {
                                events,
                                pcm: pcm24,
                                rate: SPEAKER_RATE,
                                reply,
                                feed: None,
                                append: true,
                                cut,
                            },
                            phase,
                            level,
                        }
                    }
                }
            }
        };
        let _ = job.back.send(out);
    }
}

fn log_note(host: &HostSession, note: &Mutex<Note>) {
    let mut note = note.lock().unwrap_or_else(|err| err.into_inner());
    if !note.dirty {
        return;
    }
    note.dirty = false;
    let card = note.card.clone();
    host.on_prefix_draft(
        &note.partial,
        &note.guess,
        note.p_end,
        note.eot,
        card.as_deref(),
    );
}

fn wire_brain(
    duplex: &mut Duplex<Box<dyn horbm_duplex_poc::Mouth>, Ear>,
    mind: Arc<Mutex<HorbmMind>>,
    host: Arc<HostSession>,
    prefix: Option<Arc<horbm_prefix::PrefixIndex>>,
    note: Arc<Mutex<Note>>,
    last_turn: Arc<Mutex<Option<crate::reply::TurnOut>>>,
    ear_point: Arc<Mutex<Option<horbm::Heard>>>,
) {
    let mind_draft = Arc::clone(&mind);
    let note_draft = Arc::clone(&note);
    duplex.set_drafter(move |query| {
        let found = mind_draft
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .draft_line(query);
        if let Some((id, _)) = &found {
            note_draft
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .card = Some(id.clone());
        }
        found.map(|(id, text)| {
            // draft_line returns the bare phrase key or the card slug.
            // The spoken source is phrase:<key> or card:<slug>. Both sides
            // of the prerender use the bare id.
            let speak = draft_speak_id(&id, &text);
            let atomic = text.trim() == horbm::UNKNOWN_REPLY;
            DraftCard {
                id: speak,
                text,
                atomic,
            }
        })
    });
    let mind_answer = Arc::clone(&mind);
    let host_answer = Arc::clone(&host);
    duplex.set_answerer(move |heard, _question| {
        let ear = ear_point
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .take();
        let out = mind_answer
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .turn_heard(heard, ear);
        match out {
            Ok(out) => {
                host_answer.on_turn(heard, &out);
                let id = speak_id(&out.sources, &out.reply);
                // The log keeps `out.reply` (the full card). The mouth
                // says the first sourced sentence of a card.
                let text = if out.reply.trim().is_empty() {
                    horbm::UNKNOWN_REPLY.to_string()
                } else {
                    crate::brain::speech_text(&out.reply, &out.sources)
                };
                // A card is not one block. The loop speaks its first sentence
                // from the prerender and streams the rest. The miss stays one piece.
                let atomic = spoken_atomic(&out.sources, &text, out.rest.is_empty());
                *last_turn.lock().unwrap_or_else(|err| err.into_inner()) = Some(out);
                AnswerLine {
                    id,
                    text,
                    atomic,
                    speak: true,
                }
            }
            Err(err) => {
                eprintln!("duplex: brain {err}");
                AnswerLine {
                    id: String::new(),
                    text: String::new(),
                    atomic: true,
                    speak: false,
                }
            }
        }
    });
    let Some(index) = prefix else {
        return;
    };
    let note_prefix = note;
    duplex.set_prefix(move |partial| {
        let look = index.lookup(partial, 1);
        let known = look.total > 0;
        let guess = if known {
            index.complete(partial, 8, EOT_P)
        } else {
            String::new()
        };
        let yield_early = known && look.p_end >= EOT_P;
        {
            let mut slot = note_prefix.lock().unwrap_or_else(|err| err.into_inner());
            if slot.partial != partial {
                slot.dirty = true;
                slot.card = None;
            }
            slot.partial = partial.to_string();
            slot.guess = guess.clone();
            slot.p_end = look.p_end;
            slot.eot = yield_early;
        }
        PrefixHint {
            known,
            p_end: look.p_end,
            yield_early,
            guess,
        }
    });
}

/// Id the prerender must match. The same string [`crate::brain::HorbmMind::draft_line`]
/// returns: the phrase key, the card slug, or `unknown`.
/// `phrase:how are you` and `card:kettle` both lose the prefix.
/// An empty id is not a match key. The loop keeps a prerender when the id
/// is empty and the spoken line is the same.
fn speak_id(sources: &[String], reply: &str) -> String {
    for source in sources {
        if let Some(key) = source.strip_prefix("phrase:") {
            if !key.is_empty() {
                return key.to_string();
            }
        }
    }
    for source in sources {
        if let Some(id) = source.strip_prefix("card:") {
            if !id.is_empty() {
                return id.to_string();
            }
        }
    }
    if reply.trim() == horbm::UNKNOWN_REPLY
        || sources
            .iter()
            .any(|source| source == "honest:unknown" || source.starts_with("honest:"))
    {
        return "unknown".to_string();
    }
    String::new()
}

/// A card is streamed from its first sentence. Marking it atomic would hand
/// the whole card to the mouth and drop a prerender of that sentence.
/// The miss stays one piece. A short phrase with nothing after it stays one piece.
fn spoken_atomic(sources: &[String], reply: &str, rest_empty: bool) -> bool {
    if reply.trim() == horbm::UNKNOWN_REPLY {
        return true;
    }
    if sources.iter().any(|source| source.starts_with("card:")) {
        return false;
    }
    rest_empty
}

/// Bare id from a draft. `draft_line` already returns the key or the slug.
/// A prefixed id is stripped so it matches [`speak_id`].
fn draft_speak_id(id: &str, text: &str) -> String {
    let bare = id
        .strip_prefix("phrase:")
        .or_else(|| id.strip_prefix("card:"))
        .unwrap_or(id);
    if bare == "unknown" {
        return bare.to_string();
    }
    if text.trim() == horbm::UNKNOWN_REPLY {
        return "unknown".to_string();
    }
    bare.to_string()
}

fn open_ear() -> (Ear, &'static str) {
    let model = crate::optional::find_vosk();
    let Some(dir) = model.path else {
        eprintln!("duplex: vosk off ({})", model.reason);
        return (Ear::Silent, "silent");
    };
    let lib = crate::optional::find_vosk_lib();
    eprintln!("duplex: vosk {} ({})", model.state, model.reason);
    match VoskPartials::open(&dir, lib.path.as_deref()) {
        Ok(ear) => (Ear::Vosk(ear), "vosk"),
        Err(err) => {
            eprintln!("duplex: vosk off ({err})");
            (Ear::Silent, "silent")
        }
    }
}

fn audio_in(pcm: &[i16], rate: u32) -> Result<Vec<i16>, String> {
    match rate {
        16_000 => Ok(pcm.to_vec()),
        24_000 => down_24_to_16(pcm).ok_or_else(|| "resample".to_string()),
        _ => Err("bad-rate".into()),
    }
}

fn down_24_to_16(pcm: &[i16]) -> Option<Vec<i16>> {
    if pcm.is_empty() {
        return Some(Vec::new());
    }
    let input: Vec<f32> = pcm
        .iter()
        .map(|sample| f32::from(*sample) / 32768.0)
        .collect();
    let output = horbm_duplex_poc::resample_24_to_16(&input).ok()?;
    Some(output.into_iter().map(f32_to_i16).collect())
}

fn up_16_to_24(pcm: &[i16]) -> Vec<i16> {
    if pcm.iter().all(|sample| *sample == 0) {
        return Vec::new();
    }
    let input: Vec<f32> = pcm
        .iter()
        .map(|sample| f32::from(*sample) / 32768.0)
        .collect();
    match horbm_duplex_poc::resample_16_to_24(&input) {
        Ok(output) => output.into_iter().map(f32_to_i16).collect(),
        Err(_) => Vec::new(),
    }
}

fn listener_point(ear: &mut horbm_ear::Ear, pcm: &[i16; FRAME_SAMPLES]) -> Option<horbm::Heard> {
    let mut frame = [0.0f32; horbm_ear::FRAME_SAMPLES];
    if frame.len() != pcm.len() {
        return None;
    }
    for (slot, sample) in frame.iter_mut().zip(pcm.iter()) {
        *slot = f32::from(*sample) / 32768.0;
    }
    let horbm_ear::FrameOut::Heard(heard) = ear.push(&frame) else {
        return None;
    };
    let (valence, arousal, strength) = heard.offer.heard_axes()?;
    horbm::Heard::from_axes(valence, arousal, strength)
}

fn f32_to_i16(sample: f32) -> i16 {
    if !sample.is_finite() {
        return 0;
    }
    (sample * 32768.0).round().clamp(-32768.0, 32767.0) as i16
}

fn phase_after(phase: &'static str, event: &Event) -> &'static str {
    match event {
        Event::BargeIn { .. } => "listening",
        Event::Eot { .. } => "thinking",
        Event::SpeakStart { .. } | Event::FirstAudio { .. } => "speaking",
        Event::Partial { .. } if phase != "speaking" && phase != "thinking" => "listening",
        _ => phase,
    }
}

fn wrap_event(event: &Event) -> String {
    let body = event.json();
    format!(
        "{{\"schema\":\"{}\",\"type\":\"duplex\",{}",
        protocol::SCHEMA,
        &body[1..]
    )
}

fn quiet_error(code: &str) -> TurnProduct {
    TurnProduct {
        events: vec![error_json(code)],
        pcm: Vec::new(),
        rate: SPEAKER_RATE,
        reply: String::new(),
        feed: None,
        append: true,
        cut: false,
    }
}

impl Pipeline for DuplexPipeline {
    fn push_mic(&mut self, pcm: &[i16], rate: u32, t_ms: u64) -> TurnProduct {
        match self.step_mic(pcm, rate, t_ms) {
            crate::pipeline::MicStep::Product(product) => product,
            crate::pipeline::MicStep::Pending(take) => self.finish_take(take),
        }
    }

    fn step_mic(&mut self, pcm: &[i16], rate: u32, _t_ms: u64) -> crate::pipeline::MicStep {
        if let Some(err) = &self.err {
            return crate::pipeline::MicStep::Product(quiet_error(err));
        }
        match self.exchange(Kind::Audio {
            pcm: pcm.to_vec(),
            rate,
        }) {
            Ok(out) => {
                self.phase = out.phase;
                self.level = out.level;
                crate::pipeline::MicStep::Product(out.product)
            }
            Err(err) => {
                self.err = Some(err.clone());
                crate::pipeline::MicStep::Product(quiet_error(&err))
            }
        }
    }

    fn commit_pcm(&mut self, pcm: &[i16], rate: u32, t_ms: u64) -> TurnProduct {
        // POST /v1/turn shares this pipe. Begin drops the previous
        // hypothesis so a new wav cannot append to an earlier ramble.
        // /v1/mic posts a level only and never touches the recognizer.
        if let Err(err) = self.exchange(Kind::BeginTake) {
            return quiet_error(&err);
        }
        let product = self.http_take(pcm, rate, t_ms);
        let _ = self.exchange(Kind::EndTake);
        product
    }

    fn push_text(&mut self, text: &str, _t_ms: u64) -> TurnProduct {
        let out = self
            .mind
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .turn_heard(text, None);
        match out {
            Ok(out) => {
                if let Some(host) = &self.host {
                    host.on_turn(text, &out);
                }
                let reply = out.reply.clone();
                self.phase = "idle";
                TurnProduct {
                    events: vec![turn_json(&out), dot_json("idle", self.level)],
                    pcm: Vec::new(),
                    rate: SPEAKER_RATE,
                    reply,
                    feed: None,
                    append: false,
                    cut: false,
                }
            }
            Err(err) => quiet_error(&err),
        }
    }

    fn stop(&mut self) {
        if let Ok(out) = self.exchange(Kind::Stop) {
            self.phase = out.phase;
            self.level = out.level;
        } else {
            self.phase = "idle";
        }
    }

    fn tick_mood(&mut self) -> (Pad, &'static str) {
        let pad = self
            .mind
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .tick();
        match pad {
            Some(pad) => (pad.finite_or_resting(), "brain"),
            None => (Pad::RESTING, "resting"),
        }
    }

    fn persona_id(&self) -> String {
        self.mind
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .persona_id()
    }

    fn phase(&self) -> &'static str {
        self.phase
    }

    fn level(&self) -> f32 {
        self.level
    }

    fn info(&self) -> PipeInfo {
        let mind = self.mind.lock().unwrap_or_else(|err| err.into_inner());
        let knowledge_cards = mind.knowledge_cards();
        let knowledge_dir = mind.knowledge_path().display().to_string();
        drop(mind);
        PipeInfo {
            ear: self.ear_name,
            mouth: self.mouth_name,
            voice: self.mouth_name,
            clone_status: "off",
            mouth_device: "cpu",
            mind: "horbm".into(),
            vad_backend: "duplex",
            vad_ready: self.err.is_none(),
            knowledge_cards,
            knowledge_dir,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_spoken_id_matches_the_draft_key_or_slug() {
        assert_eq!(
            speak_id(&["phrase:how are you".into()], "I'm here."),
            "how are you"
        );
        assert_eq!(
            speak_id(&["card:kettle".into()], "The kettle is on the hob."),
            "kettle"
        );
        assert_eq!(
            speak_id(&["honest:unknown".into()], "I don't know."),
            "unknown"
        );
        assert_eq!(speak_id(&["pack".into()], "My name is James"), "");
        assert_eq!(draft_speak_id("how are you", "I'm here."), "how are you");
        assert_eq!(
            draft_speak_id("kettle", "The kettle is on the hob."),
            "kettle"
        );
        assert_eq!(
            draft_speak_id("phrase:how are you", "I'm here."),
            "how are you"
        );
        assert_eq!(
            draft_speak_id("card:kettle", "The kettle is on the hob."),
            "kettle"
        );
        assert_eq!(draft_speak_id("", "I don't know."), "unknown");
        assert_eq!(draft_speak_id("", "Hi there."), "");
        assert!(!spoken_atomic(
            &["card:kettle".into()],
            "The kettle is hot. It sits on the stove.",
            true
        ));
        assert!(spoken_atomic(
            &["honest:unknown".into()],
            "I don't know.",
            true
        ));
        assert!(spoken_atomic(&["phrase:thanks".into()], "Okay.", true));
    }
}
