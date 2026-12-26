// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! HORBM live emotion and persona signal bridge.
//!
//! Two companion modes, one live reading, four structural outputs.
//! Samantha is conversational pacing. Jarvis is command brevity.
//! Empathy is a weight from an 80 ms VAD snapshot (or rest, when the
//! reading is text-only). There is no phrase table and no scripted line.
//!
//! CPU arithmetic only. Zero dependencies. The heartbeat is 80 ms.

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod bridge;
mod mode;
mod oklch;
mod signal;

pub use bridge::{bridge, respond, Bridge, ResponseParams};
pub use mode::{detect_mode, CompanionMode};
pub use oklch::{empathy_at, Oklch, EMPATHY_OKLCH, NEUTRAL_OKLCH};
pub use signal::{
    empathy_weight, Affect, EmotionVector, LiveSignal, TextPacing, CONFIDENCE_FLOOR, FRAME_MS,
};

/// Empathy is the live weight. There is no scripted line to speak.
pub const CANNED_EMPATHY: bool = false;

/// Resting sentence budget for Samantha. Matches the development persona file.
pub const SAMANTHA_MAX_SENTENCES: u8 = 2;
/// Resting sentence budget for Jarvis. One line; a second only when rest allows it.
pub const JARVIS_MAX_SENTENCES: u8 = 1;

/// Samantha rest pause, ms. Voice draft `e0.pre_pause_ms`.
pub const SAMANTHA_PAUSE_E0_MS: u16 = 0;
/// Samantha pause at full empathy weight, ms. Voice draft `e1.pre_pause_ms`.
pub const SAMANTHA_PAUSE_E1_MS: u16 = 250;
/// Jarvis rest pause, ms. Voice draft `e0.pre_pause_ms`.
pub const JARVIS_PAUSE_E0_MS: u16 = 80;
/// Jarvis pause at full empathy weight, ms. Voice draft `e1.pre_pause_ms`.
pub const JARVIS_PAUSE_E1_MS: u16 = 120;

/// Hard ceiling on pause, matching `galion-emotion` `ProsodyControl`.
pub const PAUSE_MAX_MS: u16 = 400;
/// Sentence budget never exceeds the existing persona loader range.
pub const MAX_SENTENCES_CAP: u8 = 4;
