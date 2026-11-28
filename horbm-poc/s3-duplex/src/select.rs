//! Which mouth the binary opens.
//!
//! `chimera` is this workspace. `stub` is the tone. `piper` is the name
//! `horbm-poc/m1-mouth` will fill. Selecting it is an error, not a tone.

use crate::chimera_mouth::ChimeraSpeak;
use crate::mouth::{Mouth, StubMouth};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouthKind {
    Chimera,
    Piper,
    Stub,
}

pub fn parse_mouth(name: &str) -> Result<MouthKind, String> {
    match name {
        "chimera" => Ok(MouthKind::Chimera),
        "piper" => Ok(MouthKind::Piper),
        "stub" => Ok(MouthKind::Stub),
        other => Err(format!(
            "unknown mouth {other}; use chimera, piper, or stub"
        )),
    }
}

pub fn open_mouth(kind: MouthKind, dict: Option<&str>) -> Result<Box<dyn Mouth>, String> {
    match kind {
        MouthKind::Stub => Ok(Box::new(StubMouth::new())),
        MouthKind::Chimera => Ok(Box::new(ChimeraSpeak::open(dict)?)),
        MouthKind::Piper => Err(
            "mouth piper is not linked. horbm-poc/m1-mouth implements Mouth; this workspace does not invent Piper audio."
                .into(),
        ),
    }
}
