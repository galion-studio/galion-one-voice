//! Which mouth the binary opens.
//!
//! `matcha` is the default. `piper` is the same sherpa worker with the Piper
//! voice. `chimera` is the physical mouth. `stub` is the tone. A missing
//! voice file is an error from [`open_mouth`]. [`resolve_mouth`] falls back
//! instead, so the live server still starts. This crate does not invent audio.

use m1_mouth::{voice_files, Engine};

use crate::chimera_mouth::ChimeraSpeak;
use crate::duplex::SpeechCut;
use crate::live::LiveMouth;
use crate::mouth::{Mouth, StubMouth};
use crate::neural::NeuralMouth;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouthKind {
    Matcha,
    Piper,
    Chimera,
    Stub,
}

impl MouthKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Matcha => "matcha",
            Self::Piper => "piper",
            Self::Chimera => "chimera",
            Self::Stub => "stub",
        }
    }

    pub fn cut(self) -> SpeechCut {
        match self {
            Self::Matcha | Self::Piper => SpeechCut::Clause,
            Self::Chimera | Self::Stub => SpeechCut::Words2,
        }
    }
}

pub fn parse_mouth(name: &str) -> Result<MouthKind, String> {
    match name {
        "matcha" => Ok(MouthKind::Matcha),
        "piper" => Ok(MouthKind::Piper),
        "chimera" => Ok(MouthKind::Chimera),
        "stub" => Ok(MouthKind::Stub),
        other => Err(format!(
            "unknown mouth {other}; use matcha, piper, chimera, or stub"
        )),
    }
}

/// Mouth the live server opens, plus the `/health` matcha line.
///
/// `matcha` is `on` only when Matcha is the mouth that will speak.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedMouth {
    pub kind: MouthKind,
    pub matcha: &'static str,
    pub why: &'static str,
}

/// Empty, missing, or `auto`: Matcha when its files are on disk, else Piper,
/// else the tone. An explicit `piper`, `matcha`, or `stub` is kept when that
/// voice is on disk. A missing explicit voice falls back the same way.
/// `chimera` is refused.
pub fn resolve_mouth(requested: Option<&str>) -> Result<ResolvedMouth, String> {
    let name = requested.map(str::trim).filter(|text| !text.is_empty());
    match name {
        None | Some("auto") => Ok(auto_mouth()),
        Some("chimera") => Err("duplex mouth is matcha, piper, or stub".into()),
        Some(name) => Ok(keep_or_fall_back(parse_mouth(name)?)),
    }
}

fn auto_mouth() -> ResolvedMouth {
    if voice_files(Engine::Matcha).ready() {
        ResolvedMouth {
            kind: MouthKind::Matcha,
            matcha: "on",
            why: "files present",
        }
    } else if voice_files(Engine::Piper).ready() {
        ResolvedMouth {
            kind: MouthKind::Piper,
            matcha: "off",
            why: "files missing",
        }
    } else {
        ResolvedMouth {
            kind: MouthKind::Stub,
            matcha: "off",
            why: "files missing",
        }
    }
}

fn keep_or_fall_back(kind: MouthKind) -> ResolvedMouth {
    match kind {
        MouthKind::Matcha => {
            if voice_files(Engine::Matcha).ready() {
                ResolvedMouth {
                    kind,
                    matcha: "on",
                    why: "files present",
                }
            } else {
                auto_mouth()
            }
        }
        MouthKind::Piper => {
            if voice_files(Engine::Piper).ready() {
                ResolvedMouth {
                    kind,
                    matcha: "off",
                    why: "piper selected",
                }
            } else if voice_files(Engine::Matcha).ready() {
                ResolvedMouth {
                    kind: MouthKind::Matcha,
                    matcha: "on",
                    why: "piper files missing",
                }
            } else {
                ResolvedMouth {
                    kind: MouthKind::Stub,
                    matcha: "off",
                    why: "files missing",
                }
            }
        }
        MouthKind::Stub => ResolvedMouth {
            kind,
            matcha: "off",
            why: "stub selected",
        },
        MouthKind::Chimera => ResolvedMouth {
            kind: MouthKind::Stub,
            matcha: "off",
            why: "chimera refused",
        },
    }
}

pub fn open_mouth(kind: MouthKind, dict: Option<&str>) -> Result<Box<dyn Mouth>, String> {
    match kind {
        MouthKind::Stub => Ok(Box::new(StubMouth::new())),
        MouthKind::Chimera => Ok(Box::new(LiveMouth::<ChimeraSpeak>::chimera(dict)?)),
        MouthKind::Matcha => Ok(Box::new(LiveMouth::<NeuralMouth>::neural(Engine::Matcha)?)),
        MouthKind::Piper => Ok(Box::new(LiveMouth::<NeuralMouth>::neural(Engine::Piper)?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mouth::{ChunkKind, SpeakChunk};
    use m1_mouth::Engine;

    #[test]
    fn auto_uses_matcha_only_when_its_files_are_present() {
        let got = resolve_mouth(None).expect("auto");
        if voice_files(Engine::Matcha).ready() {
            assert_eq!(got.kind, MouthKind::Matcha);
            assert_eq!(got.matcha, "on");
            assert_eq!(got.why, "files present");
        } else {
            assert_ne!(got.kind, MouthKind::Matcha);
            assert_eq!(got.matcha, "off");
            assert_eq!(got.why, "files missing");
        }
    }

    #[test]
    fn chimera_is_refused_and_stub_stays() {
        assert!(resolve_mouth(Some("chimera")).is_err());
        let stub = resolve_mouth(Some("stub")).expect("stub");
        assert_eq!(stub.kind, MouthKind::Stub);
        assert_eq!(stub.matcha, "off");
        assert_eq!(stub.why, "stub selected");
    }

    #[test]
    fn matcha_speaks_when_the_voice_is_installed() {
        if !m1_mouth::voice_files(Engine::Matcha).ready() {
            eprintln!("matcha voice absent, synthesis not measured");
            return;
        }
        let mut mouth = open_mouth(MouthKind::Matcha, None).expect("matcha");
        let line = "The kettle is on the hob.";
        let mut audible = false;
        for index in 0..80 {
            let chunk = mouth.speak_chunk(SpeakChunk {
                text: line,
                index,
                kind: ChunkKind::Speech,
            });
            audible |= chunk.audible();
            if mouth.first_audio_ms().is_some() && index > 2 && !mouth.speaking() {
                break;
            }
            if mouth.first_audio_ms().is_none() {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        assert!(
            mouth.first_audio_ms().is_some(),
            "matcha worker produced no samples"
        );
        assert!(audible, "matcha produced no audible frame");
    }
}
