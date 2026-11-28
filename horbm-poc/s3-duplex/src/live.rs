//! Speech mouth plus an m2 gesture for the nod.
//!
//! Matcha and Piper synthesize on [`crate::neural::NeuralMouth`]. CHIMERA
//! stays the speech path for `--mouth chimera`. A backchannel does not enter
//! either speech mouth: it starts a breath, laugh, sigh, or mm-hm, and later
//! quiet ticks pull the rest of that gesture so the F0 contour can move.

use m1_mouth::Engine;
use m2_expressive::{nonverbal, Kind, Mood};

use crate::backchannel::{choose, Affect, BackchannelKind};
use crate::chimera_mouth::ChimeraSpeak;
use crate::color::SpeechColor;
use crate::mouth::{ChunkKind, Mouth, MouthChunk, SpeakChunk};
use crate::neural::NeuralMouth;
use crate::FRAME_SAMPLES;

pub struct LiveMouth<S> {
    speech: S,
    nod: Option<m2_expressive::Gesture>,
    /// Played while sherpa has not handed back samples yet.
    hold: Option<m2_expressive::Gesture>,
    renders: u64,
    affect: Affect,
}

impl LiveMouth<NeuralMouth> {
    pub fn neural(engine: Engine) -> Result<Self, String> {
        Ok(Self::new(NeuralMouth::open(engine)?))
    }
}

impl LiveMouth<ChimeraSpeak> {
    pub fn chimera(dict: Option<&str>) -> Result<Self, String> {
        Ok(Self::new(ChimeraSpeak::open(dict)?))
    }
}

impl<S> LiveMouth<S> {
    fn new(speech: S) -> Self {
        Self {
            speech,
            nod: None,
            hold: None,
            renders: 0,
            affect: Affect::resting(),
        }
    }

    /// Silence while the worker is still in sherpa is not the end of the turn.
    /// A short mm-hm keeps the frame audible until the clause arrives.
    fn hold_if_waiting(&mut self, frame: MouthChunk, waiting: bool) -> MouthChunk {
        if frame.audible() || !waiting {
            self.hold = None;
            return frame;
        }
        for _ in 0..2 {
            if self.hold.is_none() {
                let (_, energy) = choose(Affect::resting());
                let mood = Mood::new(energy).with_valence(0.2);
                self.hold = Some(nonverbal(Kind::MmHm, mood));
            }
            let next = self.hold.as_mut().and_then(|gesture| gesture.next_chunk());
            match next {
                Some(pcm) => {
                    let chunk = pcm_i16(&pcm);
                    if chunk.audible() {
                        return chunk;
                    }
                }
                None => self.hold = None,
            }
        }
        MouthChunk::silence()
    }

    fn start_nod(&mut self, text: &str) -> MouthChunk {
        let (_, energy) = choose(self.affect);
        let mood = Mood::new(energy).with_valence(self.affect.valence);
        let mut gesture = nonverbal(gesture_kind(text), mood);
        let chunk = match gesture.next_chunk() {
            Some(frame) => pcm_i16(&frame),
            None => MouthChunk::silence(),
        };
        self.nod = Some(gesture);
        chunk
    }
}

impl Mouth for LiveMouth<NeuralMouth> {
    fn speak_chunk(&mut self, chunk: SpeakChunk<'_>) -> MouthChunk {
        self.renders = self.renders.saturating_add(1);
        if chunk.kind == ChunkKind::Backchannel {
            return self.start_nod(chunk.text);
        }
        self.nod = None;
        let frame = self.speech.speak(chunk);
        let waiting = self.speech.speaking();
        self.hold_if_waiting(frame, waiting)
    }

    fn cancel(&mut self) {
        self.nod = None;
        self.hold = None;
        self.speech.cancel();
    }

    fn speaking(&self) -> bool {
        self.speech.speaking()
    }

    fn renders(&self) -> u64 {
        self.renders
    }

    fn name(&self) -> &str {
        self.speech.label()
    }

    fn first_audio_ms(&self) -> Option<u64> {
        self.speech.first_audio_ms()
    }

    fn pull_open(&mut self) -> Option<MouthChunk> {
        self.renders = self.renders.saturating_add(1);
        let frame = self.speech.pull();
        let waiting = self.speech.speaking();
        Some(self.hold_if_waiting(frame, waiting))
    }

    fn pull_nod(&mut self) -> Option<MouthChunk> {
        let frame = self.nod.as_mut()?.next_chunk()?;
        let chunk = pcm_i16(&frame);
        if !chunk.audible() {
            self.nod = None;
            return None;
        }
        self.renders = self.renders.saturating_add(1);
        Some(chunk)
    }

    fn end_nod(&mut self) {
        self.nod = None;
    }

    fn set_speech_color(&mut self, color: SpeechColor) {
        self.speech.set_speech_color(color);
    }

    fn set_listen_affect(&mut self, valence: f32, arousal: f32) {
        self.affect = Affect { valence, arousal };
    }
}

impl Mouth for LiveMouth<ChimeraSpeak> {
    fn speak_chunk(&mut self, chunk: SpeakChunk<'_>) -> MouthChunk {
        self.renders = self.renders.saturating_add(1);
        if chunk.kind == ChunkKind::Backchannel {
            return self.start_nod(chunk.text);
        }
        self.nod = None;
        self.speech.speak_chunk(chunk)
    }

    fn cancel(&mut self) {
        self.nod = None;
        self.speech.cancel();
    }

    fn speaking(&self) -> bool {
        self.speech.speaking()
    }

    fn renders(&self) -> u64 {
        self.renders
    }

    fn name(&self) -> &str {
        self.speech.name()
    }

    fn first_audio_ms(&self) -> Option<u64> {
        self.speech.first_audio_ms()
    }

    fn pull_nod(&mut self) -> Option<MouthChunk> {
        let frame = self.nod.as_mut()?.next_chunk()?;
        let chunk = pcm_i16(&frame);
        if !chunk.audible() {
            self.nod = None;
            return None;
        }
        self.renders = self.renders.saturating_add(1);
        Some(chunk)
    }

    fn end_nod(&mut self) {
        self.nod = None;
    }

    fn set_speech_color(&mut self, color: SpeechColor) {
        self.speech.set_speech_color(color);
    }

    fn set_listen_affect(&mut self, valence: f32, arousal: f32) {
        self.affect = Affect { valence, arousal };
    }
}

fn gesture_kind(text: &str) -> Kind {
    let norm = text.trim().to_ascii_lowercase();
    if norm.contains("sigh") {
        return Kind::Sigh;
    }
    if norm.contains("breath") {
        return Kind::Breath;
    }
    match BackchannelKind::from_text(text) {
        BackchannelKind::BreathLaugh => Kind::Laugh,
        BackchannelKind::MmHm | BackchannelKind::Yeah | BackchannelKind::Right => Kind::MmHm,
    }
}

fn pcm_i16(pcm: &[f32]) -> MouthChunk {
    let mut out = MouthChunk::silence();
    for (slot, sample) in out.pcm.iter_mut().zip(pcm.iter()).take(FRAME_SAMPLES) {
        let sample = if sample.is_finite() { *sample } else { 0.0 };
        let scaled = (sample * 32_767.0).round();
        *slot = scaled.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
    }
    out
}
