//! One 80 ms tick for the ear and the mouth.
//!
//! Order: barge silence (if armed), prosody, partial, prefix guess,
//! end-of-turn, nod or answer, then the rest of a clause already started.
//! The conductor this copies is `horbm-duplex` `tick` and
//! `galion-conductor` `on_speech`: duck at 80 ms, arm silence when the
//! next frame would pass 200 ms, stop on the frame that starts at 160 ms.
//! A listed backchannel does not arm that silence, and only the words that
//! arrived after she started speaking count. Waiting for a Vosk partial
//! misses the 160 ms stop. Echo is cancelled before that decision. The
//! zero-lag correlation is a log, not the decision.

use crate::backchannel::ListenPolicy;
use crate::barge::BargeEar;
use crate::eot::{ListenCue, Scorer, TurnMsg};
use crate::mouth::{ChunkKind, Mouth, SpeakChunk};
use crate::partials::Partials;
use crate::prefix::{first_clause, PrefixIndex, MISS};
use crate::prosody::Ear;
use crate::{BARGE_LOCK_MS, DUCK_MS, FRAME_MS, FRAME_SAMPLES};

/// Finished-line pause when `GALION_EOT_SILENCE_MS` is unset. Three 80 ms
/// frames. Fillers and unfinished words stay at 640.
pub const SENTENCE_PAUSE_MS: u32 = crate::eot::FINISHED_PAUSE_MS;

/// How the first spoken piece is chosen.
///
/// [`SpeechCut::Words2`] is the laptop-tested CHIMERA and stub cut.
/// [`SpeechCut::Clause`] is Matcha and Piper: a comma or a phrase
/// boundary, about 3 to 5 words, so the first synthesis stays short
/// without the two-word cut.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeechCut {
    Words2,
    Clause,
}

/// What the conversational prefix index said about one partial.
///
/// `guess` is a draft query for the knowledge cards. It is never spoken.
#[derive(Clone, Debug)]
pub struct PrefixHint {
    pub known: bool,
    pub p_end: f64,
    /// The caller wants the next quiet frame to yield.
    pub yield_early: bool,
    pub guess: String,
}

impl PrefixHint {
    pub fn none() -> Self {
        Self {
            known: false,
            p_end: 0.0,
            yield_early: false,
            guess: String::new(),
        }
    }
}

/// A knowledge-card line the mouth may prerender. Not dialogue text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraftCard {
    pub id: String,
    pub text: String,
    pub atomic: bool,
}

/// The line the real brain wants spoken. `speak` false leaves the mouth quiet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnswerLine {
    pub id: String,
    pub text: String,
    pub atomic: bool,
    pub speak: bool,
}

fn is_backchannel(text: &str) -> bool {
    crate::backchannel::is_listed_backchannel(text)
}

fn phrase_key(raw: &str) -> String {
    let mut out = String::new();
    let mut space = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '\'' {
            out.push(ch.to_ascii_lowercase());
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Partial {
        t_ms: u64,
        text: String,
    },
    Guess {
        t_ms: u64,
        id: String,
        text: String,
    },
    Eot {
        t_ms: u64,
        text: String,
        question: bool,
    },
    SpeakStart {
        t_ms: u64,
        text: String,
        gap_ms: u64,
        mouth: String,
    },
    FirstAudio {
        t_ms: u64,
        mouth: String,
        first_audio_ms: u64,
    },
    Backchannel {
        t_ms: u64,
        text: String,
        after_voiced_ms: u64,
    },
    BargeIn {
        t_ms: u64,
        stop_ms: u64,
    },
}

impl Event {
    pub fn t_ms(&self) -> u64 {
        match self {
            Self::Partial { t_ms, .. }
            | Self::Guess { t_ms, .. }
            | Self::Eot { t_ms, .. }
            | Self::SpeakStart { t_ms, .. }
            | Self::FirstAudio { t_ms, .. }
            | Self::Backchannel { t_ms, .. }
            | Self::BargeIn { t_ms, .. } => *t_ms,
        }
    }

    pub fn json(&self) -> String {
        match self {
            Self::Partial { t_ms, text } => {
                format!(
                    "{{\"t_ms\":{t_ms},\"event\":\"partial\",\"text\":{}}}",
                    json_str(text)
                )
            }
            Self::Guess { t_ms, id, text } => format!(
                "{{\"t_ms\":{t_ms},\"event\":\"guess\",\"id\":{},\"text\":{}}}",
                json_str(id),
                json_str(text)
            ),
            Self::Eot {
                t_ms,
                text,
                question,
            } => format!(
                "{{\"t_ms\":{t_ms},\"event\":\"eot\",\"text\":{},\"question\":{question}}}",
                json_str(text)
            ),
            Self::SpeakStart {
                t_ms,
                text,
                gap_ms,
                mouth,
            } => format!(
                "{{\"t_ms\":{t_ms},\"event\":\"speak_start\",\"text\":{},\"gap_ms\":{gap_ms},\"gap_clock\":\"frame\",\"mouth\":{}}}",
                json_str(text),
                json_str(mouth)
            ),
            Self::FirstAudio {
                t_ms,
                mouth,
                first_audio_ms,
            } => format!(
                "{{\"t_ms\":{t_ms},\"event\":\"first_audio\",\"mouth\":{},\"first_audio_ms\":{first_audio_ms},\"first_audio_clock\":\"worker\"}}",
                json_str(mouth)
            ),
            Self::Backchannel {
                t_ms,
                text,
                after_voiced_ms,
            } => format!(
                "{{\"t_ms\":{t_ms},\"event\":\"backchannel\",\"text\":{},\"after_voiced_ms\":{after_voiced_ms}}}",
                json_str(text)
            ),
            Self::BargeIn { t_ms, stop_ms } => {
                format!(
                    "{{\"t_ms\":{t_ms},\"event\":\"barge_in\",\"stop_ms\":{stop_ms},\"stop_clock\":\"frame\"}}"
                )
            }
        }
    }
}

fn json_str(text: &str) -> String {
    let mut out = String::from("\"");
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Capture delay: the silent frame is known when it ends, and speech ended
/// when the last voiced frame ended. Both ends add one frame, so the gap is
/// the distance between the two frame starts.
pub fn gap_ms(speak_frame_start: u64, last_voiced_start: u64) -> u64 {
    let speech_end = last_voiced_start.saturating_add(u64::from(FRAME_MS));
    let available = speak_frame_start.saturating_add(u64::from(FRAME_MS));
    available.saturating_sub(speech_end)
}

pub struct FrameOut {
    pub t_ms: u64,
    pub pcm: [i16; FRAME_SAMPLES],
}

impl FrameOut {
    pub fn audible(&self) -> bool {
        self.pcm.iter().any(|sample| *sample != 0)
    }
}

struct Prerender {
    id: String,
    first: String,
    pcm: [i16; FRAME_SAMPLES],
}

struct Talk {
    rest: String,
    index: u32,
    left: u32,
}

enum Floor {
    Listen,
    Talk(Talk),
}

/// Ear, prefix brain, and mouth on one virtual clock.
pub struct Duplex<M, P> {
    mouth: M,
    partials: P,
    ear: Ear,
    barge: BargeEar,
    scorer: Scorer,
    cards: PrefixIndex,
    nods: ListenPolicy,
    floor: Floor,
    prerender: Option<Prerender>,
    guess_id: Option<String>,
    last_partial: String,
    answered: String,
    last_voiced_ms: Option<u64>,
    was_quiet: bool,
    overlap_ms: u32,
    /// Quiet ticks while she talks. The first one does not clear the barge.
    barge_quiet: u32,
    /// Words already on the floor when she started. Only later words can be a nod.
    talk_partial: Option<String>,
    silence_next: bool,
    onset_ms: Option<u64>,
    t_ms: u64,
    /// When set, the remainder runs until the mouth finishes (capped), so a
    /// WAV can hold the whole reply. The measure gate leaves this off and
    /// keeps four remainder frames, enough for the barge.
    finish: bool,
    cut: SpeechCut,
    audio_logged: bool,
    prefix: Option<Box<dyn FnMut(&str) -> PrefixHint + Send>>,
    drafter: Option<Box<dyn FnMut(&str) -> Option<DraftCard> + Send>>,
    answerer: Option<Box<dyn FnMut(&str, bool) -> AnswerLine + Send>>,
    prefix_hint: PrefixHint,
    log: Vec<Event>,
    /// Mouth frames already handed to the speaker, oldest at `played_i` when full.
    /// Kept for the zero-lag echo log. The barge ear keeps its own history.
    played: [[i16; FRAME_SAMPLES]; 4],
    played_n: usize,
    played_i: usize,
    /// Last zero-lag echo guess, and how many frames would have been blocked.
    echo_log_last: bool,
    echo_log_frames: u32,
    /// Extra ticks in Talk after the synthesizer has drained, so a barge
    /// that starts as the last chunk plays can still finish.
    talk_tail: u8,
}

impl<M: Mouth, P: Partials> Duplex<M, P> {
    pub fn new(mouth: M, partials: P, cards: PrefixIndex) -> Self {
        Self {
            mouth,
            partials,
            ear: Ear::new(),
            barge: BargeEar::open(),
            scorer: Scorer::new(),
            cards,
            nods: ListenPolicy::new(),
            floor: Floor::Listen,
            prerender: None,
            guess_id: None,
            last_partial: String::new(),
            answered: String::new(),
            last_voiced_ms: None,
            was_quiet: true,
            overlap_ms: 0,
            barge_quiet: 0,
            talk_partial: None,
            silence_next: false,
            onset_ms: None,
            t_ms: 0,
            finish: false,
            cut: SpeechCut::Words2,
            audio_logged: false,
            prefix: None,
            drafter: None,
            answerer: None,
            prefix_hint: PrefixHint::none(),
            log: Vec::new(),
            played: [[0; FRAME_SAMPLES]; 4],
            played_n: 0,
            played_i: 0,
            echo_log_last: false,
            echo_log_frames: 0,
            talk_tail: 0,
        }
    }

    /// The tone measure is not a person. Silero would not hear it.
    pub fn use_energy_gate(&mut self) {
        self.barge = BargeEar::energy("synthetic tones are not speech");
    }

    /// Finished-line pause. Default 240. `GALION_EOT_SILENCE_MS` may set
    /// 160–720. Fillers and unfinished words stay at 640.
    pub fn set_sentence_ms(&mut self, ms: u32) {
        self.scorer.set_hold_ms(ms);
    }

    /// A new HTTP take. The recognizer is opened fresh, and the contour
    /// and the mouth floor belong to the previous take and must not append.
    pub fn begin_take(&mut self) {
        self.end_take();
        self.stop_mouth();
        self.floor = Floor::Listen;
        self.prerender = None;
        self.guess_id = None;
        self.last_partial.clear();
        self.answered.clear();
        self.scorer.reset();
        self.ear.reset();
        self.was_quiet = true;
        self.last_voiced_ms = None;
        self.silence_next = false;
        self.onset_ms = None;
        self.overlap_ms = 0;
        self.barge_quiet = 0;
        self.talk_partial = None;
        self.barge.reset_take();
        self.talk_tail = 0;
        self.prefix_hint = PrefixHint::none();
        self.played = [[0; FRAME_SAMPLES]; 4];
        self.played_n = 0;
        self.played_i = 0;
        self.echo_log_last = false;
        self.echo_log_frames = 0;
    }

    /// Drop the hypothesis even when this take never yielded.
    pub fn end_take(&mut self) {
        self.partials.reset();
        self.last_partial.clear();
    }

    /// Conversational prefix index. Called on every non-empty partial.
    /// The returned guess is not spoken.
    pub fn set_prefix<F>(&mut self, prefix: F)
    where
        F: FnMut(&str) -> PrefixHint + Send + 'static,
    {
        self.prefix = Some(Box::new(prefix));
    }

    /// Knowledge-card draft for the prefix guess, or for the partial when
    /// the guess is empty. `None` does not prerender.
    pub fn set_drafter<F>(&mut self, drafter: F)
    where
        F: FnMut(&str) -> Option<DraftCard> + Send + 'static,
    {
        self.drafter = Some(Box::new(drafter));
    }

    /// End-of-turn line. When set, this replaces the in-memory card confirm.
    /// The spoken text is whatever the closure returns.
    pub fn set_answerer<F>(&mut self, answerer: F)
    where
        F: FnMut(&str, bool) -> AnswerLine + Send + 'static,
    {
        self.answerer = Some(Box::new(answerer));
    }

    /// Drop the mouth and return to listening. Used when the socket stops.
    pub fn halt(&mut self) {
        self.stop_mouth();
        self.floor = Floor::Listen;
        self.prerender = None;
        self.guess_id = None;
        self.silence_next = false;
        self.onset_ms = None;
        self.overlap_ms = 0;
        self.barge_quiet = 0;
        self.talk_partial = None;
        self.barge.reset_take();
        self.echo_log_last = false;
        self.echo_log_frames = 0;
    }

    /// Matcha and Piper pass [`SpeechCut::Clause`]. CHIMERA and the stub
    /// keep the two-word cut.
    pub fn set_cut(&mut self, cut: SpeechCut) {
        self.cut = cut;
    }

    /// First piece the mouth may synthesize, then everything after it.
    ///
    /// A later sentence stays in the rest. The mouth streams that after the
    /// first sentence has started, so a card is not one synthesis. An atomic
    /// line with no later sentence, including the miss, stays one piece.
    fn cut_line(&self, text: &str, atomic: bool) -> (String, String) {
        let text = text.trim();
        if text.is_empty() {
            return (String::new(), String::new());
        }
        let (sentence, later) = split_sentence(text);
        let one_piece = atomic && later.is_empty();
        let (head, tail) = match self.cut {
            SpeechCut::Words2 => first_clause(&sentence, one_piece),
            SpeechCut::Clause => {
                if one_piece {
                    (sentence, String::new())
                } else {
                    m1_mouth::clause_cut(&sentence)
                }
            }
        };
        (head, join_rest(&tail, &later))
    }

    fn stop_mouth(&mut self) {
        self.mouth.cancel();
        self.audio_logged = false;
    }

    fn note_audio(&mut self, t_ms: u64) {
        if self.audio_logged {
            return;
        }
        let Some(ms) = self.mouth.first_audio_ms() else {
            return;
        };
        self.audio_logged = true;
        let mouth = self.mouth.name().to_string();
        self.push(Event::FirstAudio {
            t_ms,
            mouth,
            first_audio_ms: ms,
        });
    }

    /// Speak the remainder until the mouth is done, or 10 s, whichever is first.
    pub fn set_finish(&mut self, finish: bool) {
        self.finish = finish;
    }

    pub fn talking(&self) -> bool {
        matches!(self.floor, Floor::Talk(_))
    }

    /// A reply has started and the remainder budget is spent.
    pub fn reply_settled(&self) -> bool {
        let started = self
            .log
            .iter()
            .any(|event| matches!(event, Event::SpeakStart { .. }));
        started && !self.talking()
    }

    /// Silence frames after the input, so a short file can still yield
    /// and the mouth can finish. `cap` is the runaway limit. 125 is 10 s.
    pub fn follow(&mut self, cap: u32) -> Vec<FrameOut> {
        let silence = [0i16; FRAME_SAMPLES];
        let mut outs = Vec::new();
        for _ in 0..cap {
            if self.reply_settled() {
                break;
            }
            match self.tick(&silence) {
                Ok(frame) => outs.push(frame),
                Err(_) => break,
            }
        }
        outs
    }

    pub fn t_ms(&self) -> u64 {
        self.t_ms
    }

    pub fn events(&self) -> &[Event] {
        &self.log
    }

    pub fn jsonl(&self) -> String {
        let mut out = String::new();
        for event in &self.log {
            out.push_str(&event.json());
            out.push('\n');
        }
        out
    }

    pub fn mouth(&self) -> &M {
        &self.mouth
    }

    /// One frame. A short buffer is rejected and the clock does not move.
    pub fn tick(&mut self, pcm: &[i16]) -> Result<FrameOut, usize> {
        if pcm.len() != FRAME_SAMPLES {
            return Err(pcm.len());
        }
        let t_ms = self.t_ms;
        let mut out = [0i16; FRAME_SAMPLES];
        self.apply_barge(t_ms);

        // Zero-lag correlation cannot see a speaker delay. It is logged and
        // does not blank the mic or arm the barge.
        let echo = playback_echo(&self.played, self.played_n, self.played_i, pcm);
        self.echo_log_last = echo;
        if echo {
            self.echo_log_frames = self.echo_log_frames.saturating_add(1);
        }
        let heard = self.barge.hear(pcm);
        let cue = self.ear.hear(&heard.residual);
        let partial = self.partials.push_frame(&heard.residual, t_ms);
        let user_voiced = heard.user_voiced;
        if partial != self.last_partial {
            self.last_partial = partial.clone();
            if !partial.is_empty() {
                self.push(Event::Partial {
                    t_ms,
                    text: partial.clone(),
                });
            }
        }
        if let Some(prefix) = &mut self.prefix {
            self.prefix_hint = if partial.trim().is_empty() {
                PrefixHint::none()
            } else {
                prefix(&partial)
            };
        }
        let mut turn = self.scorer.push(cue, &partial);
        if self.early_yield(&partial, cue.voiced, cue.pause_ms, turn) {
            turn = TurnMsg::Yield { question: false };
        }
        let listen = self.scorer.listen();
        if cue.voiced {
            self.last_voiced_ms = Some(t_ms);
            self.nods.note_voiced(t_ms);
            if self.was_quiet && matches!(self.floor, Floor::Listen) {
                self.answered.clear();
            }
        }
        self.was_quiet = !cue.voiced;

        let talking = matches!(self.floor, Floor::Talk(_));
        if talking {
            self.on_talk(t_ms, user_voiced, &partial, &mut out);
        } else {
            self.guess_while_listening(t_ms, &partial);
            let nodded = self.maybe_nod(t_ms, !cue.voiced, &turn, listen, &mut out);
            if !nodded {
                self.maybe_answer(t_ms, &partial, &turn, &mut out);
            }
        }
        self.note_audio(t_ms);
        self.note_played(&out);
        self.barge.note_sent(&out);
        self.t_ms = t_ms.saturating_add(u64::from(FRAME_MS));
        Ok(FrameOut { t_ms, pcm: out })
    }

    fn note_played(&mut self, pcm: &[i16; FRAME_SAMPLES]) {
        self.played[self.played_i] = *pcm;
        self.played_i = (self.played_i + 1) % self.played.len();
        if self.played_n < self.played.len() {
            self.played_n += 1;
        }
    }

    fn push(&mut self, event: Event) {
        self.log.push(event);
    }

    fn apply_barge(&mut self, t_ms: u64) {
        if !self.silence_next {
            return;
        }
        self.stop_mouth();
        self.floor = Floor::Listen;
        self.prerender = None;
        self.guess_id = None;
        self.silence_next = false;
        let stop_ms = self
            .onset_ms
            .map(|onset| t_ms.saturating_sub(onset))
            .unwrap_or(0);
        self.onset_ms = None;
        self.overlap_ms = 0;
        self.barge_quiet = 0;
        self.talk_partial = None;
        self.talk_tail = 0;
        self.push(Event::BargeIn { t_ms, stop_ms });
    }

    /// Last zero-lag echo guess, and how many frames would have been blocked.
    /// The barge ear does not read this.
    pub fn echo_log(&self) -> (bool, u32) {
        (self.echo_log_last, self.echo_log_frames)
    }

    fn on_talk(&mut self, t_ms: u64, voiced: bool, partial: &str, out: &mut [i16; FRAME_SAMPLES]) {
        // A partial from the small Vosk model arrives after the 160 ms
        // stop. The barge ear arms this. "yeah" and the other listed nods
        // still do not, and only when those words are new.
        let added = new_words(self.talk_partial.as_deref().unwrap_or(""), partial);
        let nod = !added.is_empty() && is_backchannel(&added);
        let interrupt = voiced && !nod;
        if interrupt {
            if self.onset_ms.is_none() {
                self.onset_ms = Some(t_ms);
            }
            self.barge_quiet = 0;
            self.overlap_ms = self.overlap_ms.saturating_add(FRAME_MS);
            if self.overlap_ms.saturating_add(FRAME_MS) > BARGE_LOCK_MS {
                self.silence_next = true;
            }
        } else if !voiced && !self.silence_next {
            // One quiet tick is a syllable dip. The next one clears the run.
            self.barge_quiet = self.barge_quiet.saturating_add(1);
            if self.barge_quiet > 1 {
                self.overlap_ms = 0;
                self.onset_ms = None;
                self.barge_quiet = 0;
            }
        }
        let (rest, index, left) = match &self.floor {
            Floor::Talk(talk) => (talk.rest.clone(), talk.index, talk.left),
            Floor::Listen => return,
        };
        // Piper drops `speaking` when the buffer is copied, while the
        // client is still playing that buffer. Stay in Talk for two more
        // frames, and for as long as a barge is already counting.
        if left == 0 || (index > 0 && !self.mouth.speaking()) {
            let barging = self.overlap_ms > 0 || self.silence_next;
            if !barging {
                self.talk_tail = self.talk_tail.saturating_add(1);
                if self.talk_tail >= 2 {
                    self.floor = Floor::Listen;
                    self.talk_tail = 0;
                    self.talk_partial = None;
                    return;
                }
            }
        } else {
            self.talk_tail = 0;
        }
        if left == 0 {
            self.floor = Floor::Listen;
            self.talk_partial = None;
            return;
        }
        let mut chunk = self.mouth.speak_chunk(SpeakChunk {
            text: &rest,
            index,
            kind: ChunkKind::Speech,
        });
        if self.overlap_ms >= DUCK_MS {
            for sample in &mut chunk.pcm {
                *sample /= 2;
            }
        }
        *out = chunk.pcm;
        if let Floor::Talk(talk) = &mut self.floor {
            talk.index = talk.index.saturating_add(1);
            talk.left = talk.left.saturating_sub(1);
            if talk.left == 0 {
                self.floor = Floor::Listen;
                self.talk_partial = None;
            }
        }
    }

    fn early_yield(&self, partial: &str, voiced: bool, pause_ms: u32, turn: TurnMsg) -> bool {
        if voiced || !matches!(turn, TurnMsg::Hold) || !matches!(self.floor, Floor::Listen) {
            return false;
        }
        if pause_ms < self.scorer.finished_pause_ms() {
            return false;
        }
        if partial.trim().is_empty() {
            return false;
        }
        if !self.prefix_hint.known || !self.prefix_hint.yield_early {
            return false;
        }
        let heard = phrase_key(partial);
        let guess = phrase_key(&self.prefix_hint.guess);
        // A completion that adds words is not this turn. "how are you"
        // must not yield as a longer sentence the index invented.
        if !guess.is_empty() && guess != heard {
            return false;
        }
        heard.split_whitespace().count() >= 2
    }

    fn draft_for(&mut self, partial: &str) -> Option<DraftCard> {
        // The heard partial only. The prefix completion is a timing hint
        // and must not pick a different card.
        let query = partial.to_string();
        if let Some(drafter) = self.drafter.as_mut() {
            return drafter(&query);
        }
        self.cards.guess(&query).map(|card| DraftCard {
            id: card.id.clone(),
            text: card.gist.clone(),
            atomic: card.atomic,
        })
    }

    fn prerender_ready(&self, partial: &str) -> bool {
        if partial.split_whitespace().count() < 2 {
            return false;
        }
        if self.prefix.is_some() {
            return self.prefix_hint.p_end >= 0.5;
        }
        true
    }

    fn guess_while_listening(&mut self, t_ms: u64, partial: &str) {
        let partial = partial.trim();
        if partial.is_empty() || !self.prerender_ready(partial) {
            return;
        }
        let (id, text, atomic) = if let Some(card) = self.draft_for(partial) {
            (card.id, card.text, card.atomic)
        } else if self.prefix.is_some() && self.prefix_hint.p_end >= 0.5 {
            ("unknown".to_string(), MISS.to_string(), true)
        } else {
            return;
        };
        let first = self.cut_line(&text, atomic).0;
        if first.is_empty() {
            return;
        }
        let keep = self.prerender.as_ref().is_some_and(|pre| {
            let same_line =
                pre.first == first && (pre.id == id || id.is_empty() || pre.id.is_empty());
            same_line || (id.is_empty() && !pre.id.is_empty())
        });
        if keep {
            self.fill_prerender();
            return;
        }
        self.audio_logged = false;
        let chunk = self.mouth.speak_chunk(SpeakChunk {
            text: &first,
            index: 0,
            kind: ChunkKind::Speech,
        });
        let pcm = speech_samples(&chunk, self.mouth.first_audio_ms().is_some());
        self.push(Event::Guess {
            t_ms,
            id: id.clone(),
            text: first.clone(),
        });
        self.guess_id = Some(id.clone());
        self.prerender = Some(Prerender { id, first, pcm });
    }

    /// Copy speech into a silent prerender once the worker has samples.
    /// A wait-hum is not speech and is not stored.
    fn fill_prerender(&mut self) {
        let Some(pre) = &self.prerender else {
            return;
        };
        if pre.pcm.iter().any(|sample| *sample != 0) {
            return;
        }
        let Some(fresh) = self.mouth.pull_open() else {
            return;
        };
        let pcm = speech_samples(&fresh, self.mouth.first_audio_ms().is_some());
        if pcm.iter().any(|sample| *sample != 0) {
            if let Some(pre) = &mut self.prerender {
                pre.pcm = pcm;
            }
        }
    }

    fn maybe_nod(
        &mut self,
        t_ms: u64,
        quiet: bool,
        turn: &TurnMsg,
        listen: ListenCue,
        out: &mut [i16; FRAME_SAMPLES],
    ) -> bool {
        if !crate::backchannel::enabled() {
            return false;
        }
        if !quiet {
            self.mouth.end_nod();
        } else if !matches!(turn, TurnMsg::Yield { .. }) {
            if let Some(chunk) = self.mouth.pull_nod() {
                *out = chunk.pcm;
                return true;
            }
        }
        let holding = matches!(turn, TurnMsg::Hold) && matches!(listen, ListenCue::ClauseFall);
        let Some(text) = self.nods.consider(t_ms, quiet, holding) else {
            return false;
        };
        let after = self
            .last_voiced_ms
            .map(|voiced| t_ms.saturating_sub(voiced))
            .unwrap_or(0);
        let chunk = self.mouth.speak_chunk(SpeakChunk {
            text,
            index: 0,
            kind: ChunkKind::Backchannel,
        });
        *out = chunk.pcm;
        self.push(Event::Backchannel {
            t_ms,
            text: text.to_string(),
            after_voiced_ms: after,
        });
        true
    }

    fn maybe_answer(
        &mut self,
        t_ms: u64,
        partial: &str,
        turn: &TurnMsg,
        out: &mut [i16; FRAME_SAMPLES],
    ) {
        self.mouth.end_nod();
        let TurnMsg::Yield { question } = *turn else {
            return;
        };
        let partial = partial.trim();
        if partial.is_empty() || partial == self.answered {
            return;
        }
        let finished = self.partials.finish_utterance();
        let heard_owned = if finished.trim().is_empty() {
            partial.to_string()
        } else {
            finished
        };
        let heard = heard_owned.trim();
        if heard.is_empty() || heard == self.answered {
            return;
        }
        self.push(Event::Eot {
            t_ms,
            text: heard.to_string(),
            question,
        });
        let answered = if let Some(answerer) = self.answerer.as_mut() {
            Some(answerer(heard, question))
        } else {
            None
        };
        let (id, gist, atomic) = if let Some(line) = answered {
            if !line.speak {
                self.answered = heard.to_string();
                self.prerender = None;
                self.guess_id = None;
                return;
            }
            let text = if line.text.trim().is_empty() {
                MISS.to_string()
            } else {
                line.text
            };
            let atomic = line.atomic || text == MISS;
            (line.id, text, atomic)
        } else {
            match self.cards.confirm(heard) {
                Some(card) => (card.id.clone(), card.gist.clone(), card.atomic),
                None => ("unknown".to_string(), MISS.to_string(), true),
            }
        };
        let (opening, opening_rest) = self.cut_line(&gist, atomic);
        let stored = self.prerender.take();
        let kept = stored
            .as_ref()
            .and_then(|pre| kept_prerender(pre, &id, &opening, &opening_rest, &gist));
        let (first, rest, pcm) = if let Some((first, rest, pcm)) = kept {
            let audible = pcm.iter().any(|sample| *sample != 0);
            let pcm = if audible {
                pcm
            } else if let Some(fresh) = self.mouth.pull_open() {
                speech_samples(&fresh, self.mouth.first_audio_ms().is_some())
            } else {
                pcm
            };
            (first, rest, pcm)
        } else {
            let named_mismatch = stored
                .as_ref()
                .is_some_and(|pre| !pre.id.is_empty() && !id.is_empty() && pre.id != id);
            if named_mismatch {
                self.stop_mouth();
            }
            self.audio_logged = false;
            let chunk = self.mouth.speak_chunk(SpeakChunk {
                text: &opening,
                index: 0,
                kind: ChunkKind::Speech,
            });
            let pcm = speech_samples(&chunk, self.mouth.first_audio_ms().is_some());
            (opening, opening_rest, pcm)
        };
        *out = pcm;
        let gap = self
            .last_voiced_ms
            .map(|voiced| gap_ms(t_ms, voiced))
            .unwrap_or(0);
        self.push(Event::SpeakStart {
            t_ms,
            text: first,
            gap_ms: gap,
            mouth: self.mouth.name().to_string(),
        });
        self.answered = heard.to_string();
        self.guess_id = None;
        // Four remainder frames are enough for the barge gate. The file path
        // asks to finish the sentence. Atomic lines, including the miss, are
        // one chunk. 125 frames is 10 s, the runaway cap.
        // Stay in talk while the mouth still has samples, even when the
        // line was one clause. That is the window a barge can cancel.
        let left = if self.finish {
            125
        } else if rest.is_empty() {
            0
        } else {
            4
        };
        if left == 0 {
            self.floor = Floor::Listen;
            self.talk_partial = None;
        } else {
            self.talk_partial = Some(heard.to_string());
            self.barge_quiet = 0;
            self.floor = Floor::Talk(Talk {
                rest,
                index: 1,
                left,
            });
        }
    }
}

fn new_words(baseline: &str, current: &str) -> String {
    let cur = words(current);
    if cur.is_empty() {
        return String::new();
    }
    let base = words(baseline);
    if !base.is_empty() && cur.len() >= base.len() && cur[..base.len()] == base[..] {
        return cur[base.len()..].join(" ");
    }
    if base.is_empty() {
        return cur.join(" ");
    }
    // The recognizer reset, or the line was replaced. The whole line is new.
    cur.join(" ")
}

fn words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '\'' {
            cur.push(ch.to_ascii_lowercase());
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// A prerender of this card, or of its first sentence, is the line to play.
/// `None` means the mouth must start again. A different id is not reused.
fn kept_prerender(
    pre: &Prerender,
    id: &str,
    opening: &str,
    opening_rest: &str,
    full: &str,
) -> Option<(String, String, [i16; FRAME_SAMPLES])> {
    let same_id = pre.id == id || id.is_empty() || pre.id.is_empty();
    if pre.first == opening && same_id {
        return Some((opening.to_string(), opening_rest.to_string(), pre.pcm));
    }
    // The stored line is this card's first sentence. Play it and stream
    // what follows. Starting the mouth again would throw that audio away.
    if pre.id.is_empty() || pre.id != id || pre.id == "unknown" {
        return None;
    }
    let (sentence, later) = split_sentence(full);
    if sentence == pre.first {
        return Some((sentence, later, pre.pcm));
    }
    None
}

fn join_rest(tail: &str, later: &str) -> String {
    let tail = tail.trim();
    let later = later.trim();
    match (tail.is_empty(), later.is_empty()) {
        (true, true) => String::new(),
        (false, true) => tail.to_string(),
        (true, false) => later.to_string(),
        (false, false) => format!("{tail} {later}"),
    }
}

/// First sentence, then the text after it. A decimal and a short title
/// such as "Dr." stay in the sentence. No later sentence means the line
/// is already one piece.
fn split_sentence(text: &str) -> (String, String) {
    let text = text.trim();
    for (index, ch) in text.char_indices() {
        if !is_sentence_boundary(text, index, ch) {
            continue;
        }
        let end = index + ch.len_utf8();
        let rest = text[end..].trim_start();
        if rest.is_empty() {
            return (text.to_string(), String::new());
        }
        return (text[..end].trim().to_string(), rest.to_string());
    }
    (text.to_string(), String::new())
}

fn is_sentence_boundary(text: &str, index: usize, ch: char) -> bool {
    if !matches!(ch, '.' | '!' | '?') {
        return false;
    }
    let prev = text[..index].chars().next_back();
    if matches!(prev, Some(p) if p.is_ascii_digit()) {
        return false;
    }
    let next = text[index + ch.len_utf8()..].chars().next();
    match next {
        None => true,
        Some(c) if c.is_whitespace() => ch != '.' || !is_title(word_before(text, index)),
        _ => false,
    }
}

fn word_before(text: &str, index: usize) -> &str {
    let head = &text[..index];
    let start = head
        .rfind(char::is_whitespace)
        .map(|at| at + head[at..].chars().next().map(|c| c.len_utf8()).unwrap_or(1))
        .unwrap_or(0);
    &head[start..]
}

fn is_title(word: &str) -> bool {
    matches!(
        word.to_ascii_lowercase().as_str(),
        "mr" | "mrs" | "ms" | "dr" | "st" | "prof" | "sr" | "jr" | "vs" | "etc"
    )
}

/// Speech samples only. An audible frame before the worker has speech is a
/// wait-hum, and a prerender must not store or play that.
fn speech_samples(chunk: &crate::mouth::MouthChunk, worker_ready: bool) -> [i16; FRAME_SAMPLES] {
    if chunk.audible() && !worker_ready {
        return [0; FRAME_SAMPLES];
    }
    chunk.pcm
}

fn frame_rms(pcm: &[i16]) -> f32 {
    if pcm.is_empty() {
        return 0.0;
    }
    let mut sum = 0.0f64;
    for sample in pcm {
        let v = f64::from(*sample);
        sum += v * v;
    }
    (sum / pcm.len() as f64).sqrt() as f32
}

fn norm_corr(mic: &[i16], far: &[i16]) -> f32 {
    let n = mic.len().min(far.len());
    let mut dot = 0.0f64;
    let mut aa = 0.0f64;
    let mut bb = 0.0f64;
    let mut i = 0;
    while i < n {
        let x = f64::from(mic[i]);
        let y = f64::from(far[i]);
        dot += x * y;
        aa += x * x;
        bb += y * y;
        i += 8;
    }
    if aa < 1.0 || bb < 1.0 {
        return 0.0;
    }
    (dot / (aa.sqrt() * bb.sqrt())) as f32
}

/// True when this mic frame matches a mouth frame with no delay.
/// A speaker is late, so the live tick only logs this. It does not decide.
fn playback_echo(played: &[[i16; FRAME_SAMPLES]; 4], n: usize, next: usize, mic: &[i16]) -> bool {
    if n == 0 || frame_rms(mic) < crate::prosody::VOICE_RMS {
        return false;
    }
    let start = if n == played.len() { next } else { 0 };
    let mut best = 0.0f32;
    let mut far_e = 0.0f32;
    for step in 0..n {
        let far = &played[(start + step) % played.len()];
        let energy = frame_rms(far);
        if energy < crate::prosody::VOICE_RMS {
            continue;
        }
        far_e = far_e.max(energy);
        best = best.max(norm_corr(mic, far).abs());
    }
    far_e >= crate::prosody::VOICE_RMS && best >= 0.9 && frame_rms(mic) <= far_e * 2.5
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mouth::StubMouth;
    use crate::partials::ScriptedPartials;
    use crate::prefix::PrefixIndex;
    use crate::prosody::fill_tone;

    fn strong_tail() -> [(f32, i16); 8] {
        [
            (240.0, 8_000),
            (236.0, 8_000),
            (232.0, 8_000),
            (228.0, 8_000),
            (230.0, 8_000),
            (200.0, 7_000),
            (175.0, 4_000),
            (155.0, 2_000),
        ]
    }

    fn run(
        words: &[&str],
        frames: &[(f32, i16)],
        silence: usize,
    ) -> Duplex<StubMouth, ScriptedPartials> {
        let mut pcm_frames = Vec::new();
        let mut cues = Vec::new();
        let mut phase = 0.0f32;
        for (index, (hz, amp)) in frames.iter().enumerate() {
            let t = index as u64 * u64::from(FRAME_MS);
            let shown = ((index / 2) + 1).min(words.len());
            cues.push((t, words[..shown].join(" ")));
            let mut frame = [0i16; FRAME_SAMPLES];
            if *amp > 0 {
                fill_tone(&mut frame, *hz, *amp, &mut phase);
            }
            pcm_frames.push(frame);
        }
        for _ in 0..silence {
            pcm_frames.push([0i16; FRAME_SAMPLES]);
        }
        let mut duplex = Duplex::new(
            StubMouth::new(),
            ScriptedPartials::new(cues),
            PrefixIndex::fixture(),
        );
        for frame in &pcm_frames {
            duplex.tick(frame).unwrap();
        }
        duplex
    }

    #[test]
    fn a_finished_line_speaks_the_prerendered_clause_after_240_ms() {
        let duplex = run(&["where", "is", "the", "kettle"], &strong_tail(), 3);
        let guess = duplex
            .events()
            .iter()
            .find(|event| matches!(event, Event::Guess { .. }))
            .unwrap();
        let speak = duplex
            .events()
            .iter()
            .find(|event| matches!(event, Event::SpeakStart { .. }))
            .unwrap();
        assert!(guess.t_ms() < speak.t_ms());
        match speak {
            Event::SpeakStart { text, gap_ms, .. } => {
                assert_eq!(text, "The kettle");
                assert_eq!(*gap_ms, 240);
            }
            _ => unreachable!(),
        }
        assert!(!duplex
            .events()
            .iter()
            .any(|event| matches!(event, Event::Backchannel { .. })));
    }

    #[test]
    fn a_wrong_prefix_is_not_spoken() {
        let mut frames = strong_tail();
        let _ = &mut frames;
        let mut cues_words: Vec<(usize, &str)> = vec![
            (0, "where"),
            (2, "where is"),
            (4, "where is the"),
            (6, "who won the match"),
        ];
        let _ = &mut cues_words;
        let mut pcm = Vec::new();
        let mut cues = Vec::new();
        let mut phase = 0.0f32;
        for (index, (hz, amp)) in strong_tail().iter().enumerate() {
            let t = index as u64 * u64::from(FRAME_MS);
            let text = cues_words
                .iter()
                .rev()
                .find(|(at, _)| *at <= index)
                .map(|(_, text)| *text)
                .unwrap();
            cues.push((t, text.to_string()));
            let mut frame = [0i16; FRAME_SAMPLES];
            fill_tone(&mut frame, *hz, *amp, &mut phase);
            pcm.push(frame);
        }
        for _ in 0..3 {
            pcm.push([0i16; FRAME_SAMPLES]);
        }
        let mut duplex = Duplex::new(
            StubMouth::new(),
            ScriptedPartials::new(cues),
            PrefixIndex::fixture(),
        );
        for frame in &pcm {
            duplex.tick(frame).unwrap();
        }
        let spoken: Vec<_> = duplex
            .events()
            .iter()
            .filter_map(|event| match event {
                Event::SpeakStart { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(spoken, vec!["I don't know."]);
    }

    #[test]
    fn a_clause_cut_keeps_the_verb_on_the_kettle_line() {
        let mut pcm_frames = Vec::new();
        let mut cues = Vec::new();
        let mut phase = 0.0f32;
        let words = ["where", "is", "the", "kettle"];
        for (index, (hz, amp)) in strong_tail().iter().enumerate() {
            let t = index as u64 * u64::from(FRAME_MS);
            let shown = ((index / 2) + 1).min(words.len());
            cues.push((t, words[..shown].join(" ")));
            let mut frame = [0i16; FRAME_SAMPLES];
            fill_tone(&mut frame, *hz, *amp, &mut phase);
            pcm_frames.push(frame);
        }
        for _ in 0..3 {
            pcm_frames.push([0i16; FRAME_SAMPLES]);
        }
        let mut duplex = Duplex::new(
            StubMouth::new(),
            ScriptedPartials::new(cues),
            PrefixIndex::fixture(),
        );
        duplex.set_cut(SpeechCut::Clause);
        for frame in &pcm_frames {
            duplex.tick(frame).unwrap();
        }
        let spoken: Vec<_> = duplex
            .events()
            .iter()
            .filter_map(|event| match event {
                Event::SpeakStart { text, mouth, .. } => Some((text.as_str(), mouth.as_str())),
                _ => None,
            })
            .collect();
        assert_eq!(spoken, vec![("The kettle is", "stub")]);
        assert!(duplex.events().iter().any(|event| matches!(
            event,
            Event::FirstAudio {
                mouth,
                first_audio_ms: _,
                ..
            } if mouth == "stub"
        )));
    }

    #[test]
    fn silence_after_a_voiced_input_still_speaks_the_reply() {
        let mut pcm = Vec::new();
        let mut cues = Vec::new();
        let mut phase = 0.0f32;
        let words = ["where", "is", "the", "kettle"];
        for (index, (hz, amp)) in strong_tail().iter().enumerate() {
            let t = index as u64 * u64::from(FRAME_MS);
            let shown = ((index / 2) + 1).min(words.len());
            cues.push((t, words[..shown].join(" ")));
            let mut frame = [0i16; FRAME_SAMPLES];
            fill_tone(&mut frame, *hz, *amp, &mut phase);
            pcm.push(frame);
        }
        let mut duplex = Duplex::new(
            StubMouth::new(),
            ScriptedPartials::new(cues),
            PrefixIndex::fixture(),
        );
        for frame in &pcm {
            duplex.tick(frame).unwrap();
        }
        assert!(
            !duplex
                .events()
                .iter()
                .any(|event| matches!(event, Event::SpeakStart { .. })),
            "the reply started before the input ended"
        );
        let rest = duplex.follow(40);
        assert!(rest.iter().any(|frame| frame.audible()));
        assert!(duplex
            .events()
            .iter()
            .any(|event| matches!(event, Event::SpeakStart { text, .. } if text == "The kettle")));
        assert!(duplex.reply_settled());
    }

    #[test]
    fn an_early_prefix_yield_speaks_the_card_and_not_the_guess() {
        let mut pcm = Vec::new();
        let mut phase = 0.0f32;
        let mut voiced = [0i16; FRAME_SAMPLES];
        fill_tone(&mut voiced, 180.0, 8_000, &mut phase);
        pcm.push(voiced);
        for _ in 0..3 {
            pcm.push([0i16; FRAME_SAMPLES]);
        }
        let mut duplex = Duplex::new(
            StubMouth::new(),
            ScriptedPartials::new(vec![(0, "where is the kettle".into())]),
            PrefixIndex::build(Vec::new()),
        );
        duplex.set_prefix(|partial| PrefixHint {
            known: true,
            p_end: 0.8,
            yield_early: true,
            guess: partial.to_string(),
        });
        duplex.set_drafter(|query| {
            if query.contains("kettle") {
                Some(DraftCard {
                    id: "kettle".into(),
                    text: "The kettle is on the stove.".into(),
                    atomic: false,
                })
            } else {
                None
            }
        });
        duplex.set_answerer(|_heard, _question| AnswerLine {
            id: "kettle".into(),
            text: "The kettle is on the stove.".into(),
            atomic: false,
            speak: true,
        });
        for frame in &pcm {
            duplex.tick(frame).unwrap();
        }
        let spoken: Vec<_> = duplex
            .events()
            .iter()
            .filter_map(|event| match event {
                Event::SpeakStart { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(spoken, vec!["The kettle"]);
        let blob = duplex.jsonl();
        assert!(!blob.contains("please visit"));
    }

    #[test]
    fn a_copy_of_the_mouth_is_echo_and_another_tone_is_not() {
        let mut far = [0i16; FRAME_SAMPLES];
        let mut phase = 0.0f32;
        fill_tone(&mut far, 180.0, 8_000, &mut phase);
        let played = [far, far, far, far];
        assert!(playback_echo(&played, 4, 0, &far));
        let mut mic = [0i16; FRAME_SAMPLES];
        let mut phase = 0.2f32;
        fill_tone(&mut mic, 310.0, 8_000, &mut phase);
        assert!(!playback_echo(&played, 4, 0, &mic));
        assert!(!playback_echo(&played, 0, 0, &mic));
    }

    #[test]
    fn one_quiet_frame_does_not_drop_the_barge() {
        let mut pcm = Vec::new();
        let mut phase = 0.0f32;
        for (hz, amp) in strong_tail() {
            let mut frame = [0i16; FRAME_SAMPLES];
            fill_tone(&mut frame, hz, amp, &mut phase);
            pcm.push(frame);
        }
        pcm.push([0i16; FRAME_SAMPLES]);
        let barge_at = pcm.len();
        let pattern = [8_000i16, 0, 8_000, 8_000];
        for amp in pattern {
            let mut frame = [0i16; FRAME_SAMPLES];
            if amp > 0 {
                fill_tone(&mut frame, 310.0, amp, &mut phase);
            }
            pcm.push(frame);
        }
        let mut cues = vec![(0, "where is the kettle".into())];
        cues.push((barge_at as u64 * u64::from(FRAME_MS), String::new()));
        let mut duplex = Duplex::new(
            StubMouth::new(),
            ScriptedPartials::new(cues),
            PrefixIndex::fixture(),
        );
        duplex.set_finish(true);
        for frame in &pcm {
            duplex.tick(frame).unwrap();
        }
        let stops: Vec<u64> = duplex
            .events()
            .iter()
            .filter_map(|event| match event {
                Event::BargeIn { stop_ms, .. } => Some(*stop_ms),
                _ => None,
            })
            .collect();
        assert_eq!(stops, vec![240], "events {}", duplex.jsonl());
    }

    #[test]
    fn an_old_okay_does_not_block_a_new_loud_interrupt() {
        let mut pcm = Vec::new();
        let mut phase = 0.0f32;
        for (hz, amp) in strong_tail() {
            let mut frame = [0i16; FRAME_SAMPLES];
            fill_tone(&mut frame, hz, amp, &mut phase);
            pcm.push(frame);
        }
        pcm.push([0i16; FRAME_SAMPLES]);
        for _ in 0..4 {
            let mut frame = [0i16; FRAME_SAMPLES];
            fill_tone(&mut frame, 310.0, 8_000, &mut phase);
            pcm.push(frame);
        }
        let mut duplex = Duplex::new(
            StubMouth::new(),
            ScriptedPartials::new(vec![(0, "okay".into())]),
            PrefixIndex::fixture(),
        );
        duplex.set_finish(true);
        for frame in &pcm {
            duplex.tick(frame).unwrap();
        }
        let stops: Vec<u64> = duplex
            .events()
            .iter()
            .filter_map(|event| match event {
                Event::BargeIn { stop_ms, .. } => Some(*stop_ms),
                _ => None,
            })
            .collect();
        assert_eq!(stops, vec![160], "events {}", duplex.jsonl());
    }

    #[test]
    fn energy_over_a_reply_barges_without_a_partial() {
        let mut pcm = Vec::new();
        let mut phase = 0.0f32;
        for (hz, amp) in strong_tail() {
            let mut frame = [0i16; FRAME_SAMPLES];
            fill_tone(&mut frame, hz, amp, &mut phase);
            pcm.push(frame);
        }
        for _ in 0..3 {
            pcm.push([0i16; FRAME_SAMPLES]);
        }
        let barge_at = pcm.len();
        for _ in 0..4 {
            let mut frame = [0i16; FRAME_SAMPLES];
            fill_tone(&mut frame, 310.0, 8_000, &mut phase);
            pcm.push(frame);
        }
        let mut cues = vec![(0, "where is the kettle".into())];
        cues.push((barge_at as u64 * u64::from(FRAME_MS), String::new()));
        let mut duplex = Duplex::new(
            StubMouth::new(),
            ScriptedPartials::new(cues),
            PrefixIndex::fixture(),
        );
        duplex.set_finish(true);
        for frame in &pcm {
            duplex.tick(frame).unwrap();
        }
        let stops: Vec<u64> = duplex
            .events()
            .iter()
            .filter_map(|event| match event {
                Event::BargeIn { stop_ms, .. } => Some(*stop_ms),
                _ => None,
            })
            .collect();
        assert_eq!(stops, vec![160], "events {}", duplex.jsonl());
    }

    fn quiet_line(text: &str) -> Vec<[i16; FRAME_SAMPLES]> {
        let mut pcm = Vec::new();
        let mut phase = 0.0f32;
        let mut voiced = [0i16; FRAME_SAMPLES];
        fill_tone(&mut voiced, 180.0, 8_000, &mut phase);
        pcm.push(voiced);
        for _ in 0..3 {
            pcm.push([0i16; FRAME_SAMPLES]);
        }
        let _ = text;
        pcm
    }

    #[test]
    fn an_empty_id_keeps_the_prerender_of_the_same_line() {
        let pcm = quiet_line("where is the kettle");
        let mut duplex = Duplex::new(
            StubMouth::new(),
            ScriptedPartials::new(vec![(0, "where is the kettle".into())]),
            PrefixIndex::build(Vec::new()),
        );
        duplex.set_prefix(|partial| PrefixHint {
            known: true,
            p_end: 0.8,
            yield_early: true,
            guess: partial.to_string(),
        });
        duplex.set_drafter(|_| {
            Some(DraftCard {
                id: String::new(),
                text: "The kettle is on the stove.".into(),
                atomic: false,
            })
        });
        duplex.set_answerer(|_heard, _question| AnswerLine {
            id: String::new(),
            text: "The kettle is on the stove.".into(),
            atomic: false,
            speak: true,
        });
        for frame in &pcm {
            duplex.tick(frame).unwrap();
        }
        assert_eq!(duplex.mouth().cancels(), 0, "{}", duplex.jsonl());
        let spoken: Vec<_> = duplex
            .events()
            .iter()
            .filter_map(|event| match event {
                Event::SpeakStart { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(spoken, vec!["The kettle"]);
    }

    #[test]
    fn a_miss_prerender_is_kept_when_the_id_is_unknown() {
        let pcm = quiet_line("what is a kettle");
        let mut duplex = Duplex::new(
            StubMouth::new(),
            ScriptedPartials::new(vec![(0, "what is a kettle".into())]),
            PrefixIndex::build(Vec::new()),
        );
        duplex.set_prefix(|partial| PrefixHint {
            known: true,
            p_end: 0.8,
            yield_early: true,
            guess: partial.to_string(),
        });
        duplex.set_drafter(|_| None);
        duplex.set_answerer(|_heard, _question| AnswerLine {
            id: "unknown".into(),
            text: "I don't know.".into(),
            atomic: true,
            speak: true,
        });
        for frame in &pcm {
            duplex.tick(frame).unwrap();
        }
        assert_eq!(duplex.mouth().cancels(), 0, "{}", duplex.jsonl());
        let spoken: Vec<_> = duplex
            .events()
            .iter()
            .filter_map(|event| match event {
                Event::SpeakStart { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(spoken, vec!["I don't know."]);
    }

    #[test]
    fn a_low_end_probability_does_not_start_a_prerender() {
        let pcm = quiet_line("where is the kettle");
        let mut duplex = Duplex::new(
            StubMouth::new(),
            ScriptedPartials::new(vec![(0, "where is the kettle".into())]),
            PrefixIndex::build(Vec::new()),
        );
        duplex.set_prefix(|_| PrefixHint {
            known: true,
            p_end: 0.4,
            yield_early: false,
            guess: String::new(),
        });
        duplex.set_drafter(|_| {
            Some(DraftCard {
                id: "card:kettle".into(),
                text: "The kettle is on the stove.".into(),
                atomic: false,
            })
        });
        for frame in &pcm {
            duplex.tick(frame).unwrap();
        }
        assert!(!duplex
            .events()
            .iter()
            .any(|event| matches!(event, Event::Guess { .. })));
    }

    #[test]
    fn one_word_does_not_start_a_prerender() {
        let pcm = quiet_line("hello");
        let mut duplex = Duplex::new(
            StubMouth::new(),
            ScriptedPartials::new(vec![(0, "hello".into())]),
            PrefixIndex::build(Vec::new()),
        );
        duplex.set_prefix(|_| PrefixHint {
            known: true,
            p_end: 0.9,
            yield_early: true,
            guess: "hello".into(),
        });
        duplex.set_drafter(|_| {
            Some(DraftCard {
                id: "phrase:hello".into(),
                text: "Hi there.".into(),
                atomic: true,
            })
        });
        for frame in &pcm {
            duplex.tick(frame).unwrap();
        }
        assert!(!duplex
            .events()
            .iter()
            .any(|event| matches!(event, Event::Guess { .. })));
    }

    /// The card was already spoken as its first sentence. A longer answer
    /// must play that audio. Starting the mouth again would throw it away
    /// and synthesize the whole card.
    #[test]
    fn a_prerendered_card_sentence_is_not_discarded() {
        let pcm = quiet_line("where is the kettle");
        let sentence = "The kettle is hot.";
        let card = "The kettle is hot. It sits on the stove and whistles loudly.";
        let mut duplex = Duplex::new(
            RecMouth::new(),
            ScriptedPartials::new(vec![(0, "where is the kettle".into())]),
            PrefixIndex::build(Vec::new()),
        );
        duplex.set_cut(SpeechCut::Clause);
        duplex.set_prefix(|partial| PrefixHint {
            known: true,
            p_end: 0.8,
            yield_early: true,
            guess: partial.to_string(),
        });
        duplex.set_drafter(|_| {
            Some(DraftCard {
                id: "kettle".into(),
                text: sentence.into(),
                atomic: false,
            })
        });
        duplex.set_answerer(|_heard, _question| AnswerLine {
            id: "kettle".into(),
            text: card.into(),
            atomic: true,
            speak: true,
        });
        let mut spoken = None;
        for frame in &pcm {
            let out = duplex.tick(frame).unwrap();
            if spoken.is_none()
                && duplex
                    .events()
                    .iter()
                    .any(|event| matches!(event, Event::SpeakStart { .. }))
            {
                spoken = Some(out.pcm);
            }
        }
        assert_eq!(duplex.mouth().cancels, 0, "{}", duplex.jsonl());
        assert_eq!(
            duplex.mouth().opens,
            vec![sentence.to_string()],
            "{}",
            duplex.jsonl()
        );
        let spoken = spoken.expect("the card never started");
        assert_eq!(
            spoken[0], 1_000,
            "the prerender frame was not the one played"
        );
        let said: Vec<_> = duplex
            .events()
            .iter()
            .filter_map(|event| match event {
                Event::SpeakStart { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(said, vec![sentence]);
    }
}

#[cfg(test)]
struct RecMouth {
    opens: Vec<String>,
    cancels: u32,
    gen: i16,
}

#[cfg(test)]
impl RecMouth {
    fn new() -> Self {
        Self {
            opens: Vec::new(),
            cancels: 0,
            gen: 0,
        }
    }
}

#[cfg(test)]
impl crate::mouth::Mouth for RecMouth {
    fn speak_chunk(&mut self, chunk: crate::mouth::SpeakChunk<'_>) -> crate::mouth::MouthChunk {
        let mut pcm = [0i16; FRAME_SAMPLES];
        if chunk.kind == crate::mouth::ChunkKind::Speech
            && chunk.index == 0
            && !chunk.text.trim().is_empty()
        {
            self.gen = self.gen.saturating_add(1);
            self.opens.push(chunk.text.to_string());
            pcm[0] = self.gen.saturating_mul(1_000);
        }
        crate::mouth::MouthChunk { pcm }
    }

    fn cancel(&mut self) {
        self.cancels = self.cancels.saturating_add(1);
    }

    fn first_audio_ms(&self) -> Option<u64> {
        Some(1)
    }

    fn name(&self) -> &str {
        "rec"
    }
}
