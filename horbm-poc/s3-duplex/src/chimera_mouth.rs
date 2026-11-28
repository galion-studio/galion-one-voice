//! CHIMERA mouth for the duplex clock.
//!
//! Words go through `s2-speak`: CMUdict or letter-to-sound, then CHIMERA's
//! gestural score, pulled one 80 ms chunk at a time at 16 kHz. [`Mouth::cancel`]
//! drops that score so a barge stops the next frame.
//!
//! A backchannel is a separate CHIMERA voice on the `/m/` hum (`s1-chimera`
//! [`Posture::Hum`]), so the nod does not move the speech articulators.
//! `m2-expressive` replaces this branch later. The speech voice is untouched.

use s1_chimera::{BodyFrame, ChimeraMouth, Phase, Posture};
use s2_speak::{Prosody, Speaker, DUPLEX_LEAD_S};

use crate::color::SpeechColor;
use crate::mouth::{ChunkKind, Mouth, MouthChunk, SpeakChunk};
use crate::FRAME_SAMPLES;

pub struct ChimeraSpeak {
    speaker: Speaker,
    nod: ChimeraMouth,
    hum: BodyFrame,
    renders: u64,
    first_audio_ms: Option<u64>,
    prosody: Prosody,
}

impl ChimeraSpeak {
    /// Letter-to-sound when `dict` is `None`. `dict` is CMUdict text, already decoded.
    pub fn open(dict: Option<&str>) -> Result<Self, String> {
        let speaker = Speaker::duplex(dict)?;
        let mut nod = ChimeraMouth::new();
        let hum = hum_frame();
        // The first hum frame is the gate attack. Warm the nod voice so the
        // 80 ms nod the loop plays is already the hum, not the attack.
        for _ in 0..6 {
            let _ = nod.render_frame(&hum);
        }
        Ok(Self {
            speaker,
            nod,
            hum,
            renders: 0,
            first_audio_ms: None,
            prosody: Prosody::NEUTRAL,
        })
    }

    pub fn set_speech_color(&mut self, color: SpeechColor) {
        self.prosody = Prosody {
            mood: if color == SpeechColor::NEUTRAL {
                "neutral"
            } else {
                "turn"
            },
            rate: f64::from(color.rate()),
            pitch_st: f64::from(color.pitch_st()),
            energy: f64::from(color.energy()),
            pre_pause_ms: color.pause_ms,
        };
    }

    fn pull(&mut self, rest: Option<&str>) -> MouthChunk {
        match self.speaker.next_chunk(rest) {
            Ok(pcm) => MouthChunk { pcm: to_i16(&pcm) },
            Err(_) => MouthChunk::silence(),
        }
    }

    fn nod_chunk(&mut self) -> MouthChunk {
        let pcm = self.nod.render_frame(&self.hum);
        MouthChunk { pcm: to_i16(&pcm) }
    }
}

impl Mouth for ChimeraSpeak {
    fn speak_chunk(&mut self, chunk: SpeakChunk<'_>) -> MouthChunk {
        let started = std::time::Instant::now();
        self.renders = self.renders.saturating_add(1);
        if chunk.kind == ChunkKind::Speech && chunk.index == 0 {
            self.first_audio_ms = None;
        }
        let spoken = if chunk.kind == ChunkKind::Backchannel {
            self.nod_chunk()
        } else {
            let text = chunk.text.trim();
            if text.is_empty() {
                MouthChunk::silence()
            } else if chunk.index == 0 {
                self.speaker.cancel_speech();
                if self
                    .speaker
                    .start_at(text, self.prosody, DUPLEX_LEAD_S)
                    .is_err()
                {
                    MouthChunk::silence()
                } else {
                    self.pull(None)
                }
            } else if !self.speaker.speech_open() {
                MouthChunk::silence()
            } else {
                self.pull(Some(text))
            }
        };
        if chunk.kind == ChunkKind::Speech && spoken.audible() && self.first_audio_ms.is_none() {
            self.first_audio_ms = Some(started.elapsed().as_millis() as u64);
        }
        spoken
    }

    fn cancel(&mut self) {
        self.speaker.cancel_speech();
        self.first_audio_ms = None;
    }

    fn speaking(&self) -> bool {
        self.speaker.speech_open()
    }

    fn renders(&self) -> u64 {
        self.renders
    }

    fn name(&self) -> &str {
        "chimera"
    }

    fn first_audio_ms(&self) -> Option<u64> {
        self.first_audio_ms
    }

    fn set_speech_color(&mut self, color: SpeechColor) {
        ChimeraSpeak::set_speech_color(self, color);
    }
}

/// One nasal hum. Volume and F0 go through the body-frame map.
fn hum_frame() -> BodyFrame {
    BodyFrame {
        phase: Phase::Speech,
        volume: 0.7,
        f0_hz: 150.0,
        flow: -0.5,
        pressure: 1.0,
        open_quotient: 0.65,
        breathiness: 0.2,
        nasal_coupling: 1.0,
        mouth_openness: 0.15,
        pause: false,
        posture: Posture::Hum,
    }
}

fn to_i16(pcm: &[f32]) -> [i16; FRAME_SAMPLES] {
    let mut out = [0i16; FRAME_SAMPLES];
    for (slot, sample) in out.iter_mut().zip(pcm.iter()) {
        let sample = if sample.is_finite() { *sample } else { 0.0 };
        let scaled = (sample * 32767.0).round();
        *slot = scaled.clamp(f32::from(i16::MIN), f32::from(i16::MAX)) as i16;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speech_is_audible_a_nod_does_not_drop_it_and_cancel_stops_the_rest() {
        let mut mouth = ChimeraSpeak::open(None).expect("chimera");
        let first = mouth.speak_chunk(SpeakChunk {
            text: "The kettle",
            index: 0,
            kind: ChunkKind::Speech,
        });
        assert!(first.audible(), "first clause was silent");
        assert!(mouth.speaking());
        let nod = mouth.speak_chunk(SpeakChunk {
            text: "mm-hm",
            index: 0,
            kind: ChunkKind::Backchannel,
        });
        assert!(nod.audible(), "mm-hm hum was silent");
        assert!(mouth.speaking(), "the nod closed the speech score");
        let rest = mouth.speak_chunk(SpeakChunk {
            text: "is on the hob.",
            index: 1,
            kind: ChunkKind::Speech,
        });
        assert!(rest.audible(), "the remainder was silent after the nod");
        mouth.cancel();
        assert!(!mouth.speaking());
        let stopped = mouth.speak_chunk(SpeakChunk {
            text: "is on the hob.",
            index: 2,
            kind: ChunkKind::Speech,
        });
        assert!(!stopped.audible(), "cancel did not stop the mouth");
    }

    #[test]
    fn a_miss_line_is_one_audible_chunk() {
        let mut mouth = ChimeraSpeak::open(None).expect("chimera");
        let miss = mouth.speak_chunk(SpeakChunk {
            text: "I don't know.",
            index: 0,
            kind: ChunkKind::Speech,
        });
        assert!(miss.audible());
    }
}
