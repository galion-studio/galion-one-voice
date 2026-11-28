//! Which mouth the binary opens.
//!
//! `matcha` is the default. `piper` is the same sherpa worker with the Piper
//! voice. `chimera` is the physical mouth. `stub` is the tone. A missing
//! voice file is an error. This crate does not invent that audio.

use m1_mouth::Engine;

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

pub fn open_mouth(kind: MouthKind, dict: Option<&str>) -> Result<Box<dyn Mouth>, String> {
    match kind {
        MouthKind::Stub => Ok(Box::new(StubMouth::new())),
        MouthKind::Chimera => Ok(Box::new(LiveMouth::<ChimeraSpeak>::chimera(dict)?)),
        MouthKind::Matcha => Ok(Box::new(LiveMouth::<NeuralMouth>::neural(Engine::Matcha)?)),
        MouthKind::Piper => Ok(Box::new(LiveMouth::<NeuralMouth>::neural(Engine::Piper)?)),
    }
}
