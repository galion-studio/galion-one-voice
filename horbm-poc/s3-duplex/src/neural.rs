//! Matcha or Piper off the 80 ms tick.
//!
//! sherpa-onnx lives on one worker thread. [`NeuralMouth::speak`] copies a
//! frame out of the buffer and returns. The worker synthesizes the next
//! clause as soon as the previous one is in the buffer, so the second clause
//! renders while the first is playing. A barge bumps the generation and the
//! tick stops copying; the in-flight ONNX call is discarded when it returns.

use std::collections::VecDeque;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use m1_mouth::{clause_list, voice_files, Engine, PiperMouth, FRAME_SAMPLES};

use crate::color::SpeechColor;
use crate::mouth::{ChunkKind, MouthChunk, SpeakChunk};

enum Kick {
    Work,
    Stop,
}

struct Buf {
    gen: u64,
    queue: VecDeque<String>,
    seen: Vec<String>,
    pcm: Vec<f32>,
    cursor: usize,
    busy: bool,
    /// True from the moment a clause is queued until its samples are copied out.
    open: bool,
    started: Option<Instant>,
    first_audio_us: Option<u64>,
    /// Piper/Matcha speed. 1.0 is the resting rate.
    speed: f32,
}

impl Buf {
    fn empty() -> Self {
        Self {
            gen: 0,
            queue: VecDeque::new(),
            seen: Vec::new(),
            pcm: Vec::new(),
            cursor: 0,
            busy: false,
            open: false,
            started: None,
            first_audio_us: None,
            speed: 1.0,
        }
    }

    fn speaking(&self) -> bool {
        self.open || self.busy || !self.queue.is_empty() || self.cursor < self.pcm.len()
    }

    fn take_frame(&mut self) -> [i16; FRAME_SAMPLES] {
        let pending = self.pcm.len().saturating_sub(self.cursor);
        let finished = !self.busy && self.queue.is_empty();
        if finished && pending == 0 {
            self.open = false;
            return [0; FRAME_SAMPLES];
        }
        if pending == 0 || (pending < FRAME_SAMPLES && !finished) {
            return [0; FRAME_SAMPLES];
        }
        let n = pending.min(FRAME_SAMPLES);
        let mut pcm = [0i16; FRAME_SAMPLES];
        for (index, slot) in pcm.iter_mut().take(n).enumerate() {
            *slot = sample_i16(self.pcm[self.cursor + index]);
        }
        self.cursor += n;
        if self.cursor >= self.pcm.len() && finished {
            self.open = false;
        }
        pcm
    }
}

fn sample_i16(sample: f32) -> i16 {
    if !sample.is_finite() {
        return 0;
    }
    (sample * 32_767.0).round().clamp(-32_768.0, 32_767.0) as i16
}

fn note_first(buf: &mut Buf, pcm: &[f32]) {
    if buf.first_audio_us.is_some() {
        return;
    }
    let audible = pcm
        .iter()
        .any(|sample| sample.is_finite() && sample.abs() > 1.0e-4);
    if !audible {
        return;
    }
    if let Some(started) = buf.started {
        buf.first_audio_us = Some(started.elapsed().as_micros() as u64);
    }
}

fn worker(mut mouth: PiperMouth, rx: Receiver<Kick>, shared: Arc<Mutex<Buf>>) {
    loop {
        let job = {
            let mut buf = lock(&shared);
            if let Some(text) = buf.queue.pop_front() {
                let gen = buf.gen;
                let speed = buf.speed;
                buf.busy = true;
                Some((gen, text, speed))
            } else {
                buf.busy = false;
                None
            }
        };
        if let Some((gen, text, speed)) = job {
            mouth.set_speed(speed);
            let pcm = mouth.synthesize(&text);
            let mut buf = lock(&shared);
            if buf.gen == gen {
                match pcm {
                    Ok(pcm) => {
                        note_first(&mut buf, &pcm);
                        buf.pcm.extend(pcm);
                    }
                    Err(_) => {
                        if buf.queue.is_empty() && buf.cursor >= buf.pcm.len() {
                            buf.open = false;
                        }
                    }
                }
            }
            continue;
        }
        match rx.recv() {
            Ok(Kick::Stop) | Err(_) => break,
            Ok(Kick::Work) => continue,
        }
    }
}

fn lock(shared: &Mutex<Buf>) -> std::sync::MutexGuard<'_, Buf> {
    shared.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// One sherpa voice. The 80 ms tick never calls into ONNX.
pub struct NeuralMouth {
    engine: Engine,
    tx: Sender<Kick>,
    buf: Arc<Mutex<Buf>>,
    join: Option<JoinHandle<()>>,
}

impl NeuralMouth {
    pub fn open(engine: Engine) -> Result<Self, String> {
        let files = voice_files(engine);
        if !files.ready() {
            let missing: Vec<_> = files
                .missing()
                .iter()
                .map(|path| path.display().to_string())
                .collect();
            return Err(format!(
                "voice files missing: {}. Run m1-mouth/scripts/fetch-voice.sh{}",
                missing.join(", "),
                if engine == Engine::Matcha {
                    " and m1-mouth/scripts/fetch-matcha.sh"
                } else {
                    ""
                }
            ));
        }
        let buf = Arc::new(Mutex::new(Buf::empty()));
        let (tx, rx) = mpsc::channel();
        let (boot_tx, boot_rx) = mpsc::channel();
        let shared = Arc::clone(&buf);
        let join = thread::Builder::new()
            .name("sherpa-mouth".into())
            .spawn(move || {
                let mouth = match PiperMouth::open_in(&files, false) {
                    Ok(mouth) => mouth,
                    Err(err) => {
                        let _ = boot_tx.send(Err(err));
                        return;
                    }
                };
                if boot_tx.send(Ok(())).is_err() {
                    return;
                }
                worker(mouth, rx, shared);
            })
            .map_err(|err| format!("sherpa worker: {err}"))?;
        match boot_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                engine,
                tx,
                buf,
                join: Some(join),
            }),
            Ok(Err(err)) => {
                let _ = join.join();
                Err(err)
            }
            Err(_) => {
                let _ = join.join();
                Err("sherpa worker stopped before the voice opened".into())
            }
        }
    }

    pub fn label(&self) -> &'static str {
        self.engine.name()
    }

    pub fn speaking(&self) -> bool {
        lock(&self.buf).speaking()
    }

    pub fn first_audio_ms(&self) -> Option<u64> {
        lock(&self.buf)
            .first_audio_us
            .map(|us| us.saturating_add(500) / 1_000)
    }

    pub fn speak(&mut self, chunk: SpeakChunk<'_>) -> MouthChunk {
        if chunk.kind == ChunkKind::Backchannel {
            return MouthChunk::silence();
        }
        let text = chunk.text.trim();
        if chunk.index == 0 {
            self.restart(text);
        } else if !text.is_empty() {
            self.push_text(text);
        }
        self.copy_frame()
    }

    pub fn pull(&mut self) -> MouthChunk {
        self.copy_frame()
    }

    pub fn set_speech_color(&mut self, color: SpeechColor) {
        let speed = color.rate();
        lock(&self.buf).speed = if speed.is_finite() {
            speed.clamp(0.80, 1.30)
        } else {
            1.0
        };
    }

    pub fn cancel(&mut self) {
        let mut buf = lock(&self.buf);
        buf.gen = buf.gen.wrapping_add(1);
        buf.queue.clear();
        buf.seen.clear();
        buf.pcm.clear();
        buf.cursor = 0;
        buf.started = None;
        buf.first_audio_us = None;
        buf.busy = false;
        buf.open = false;
    }

    fn restart(&self, text: &str) {
        {
            let mut buf = lock(&self.buf);
            buf.gen = buf.gen.wrapping_add(1);
            buf.queue.clear();
            buf.seen.clear();
            buf.pcm.clear();
            buf.cursor = 0;
            buf.started = Some(Instant::now());
            buf.first_audio_us = None;
            buf.busy = false;
            buf.open = false;
        }
        self.push_text(text);
    }

    fn push_text(&self, text: &str) {
        if text.is_empty() {
            return;
        }
        let mut buf = lock(&self.buf);
        if buf.seen.iter().any(|seen| seen == text) {
            return;
        }
        buf.seen.push(text.to_string());
        let clauses = clause_list(text);
        if clauses.is_empty() {
            return;
        }
        buf.open = true;
        for clause in clauses {
            buf.queue.push_back(clause);
        }
        drop(buf);
        let _ = self.tx.send(Kick::Work);
    }

    fn copy_frame(&self) -> MouthChunk {
        MouthChunk {
            pcm: lock(&self.buf).take_frame(),
        }
    }
}

impl Drop for NeuralMouth {
    fn drop(&mut self) {
        let _ = self.tx.send(Kick::Stop);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}
