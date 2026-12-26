// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs

//! Typed `galion-companion/1` frames.

use serde::{Deserialize, Serialize};

use crate::error::ProtocolError;
use crate::limits::{
    MAX_ACTION_ID_CHARS, MAX_CARD_ID_CHARS, MAX_CODE_CHARS, MAX_MESSAGE_BYTES, MAX_PROVENANCE_BYTES,
    MAX_SESSION_ID_CHARS, MAX_SUMMARY_BYTES, MAX_TEXT_BYTES, MAX_VIEWPORT, LATENCY_MS_MAX,
};

/// Device surface that opened the companion socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Surface {
    Desktop,
    Phone,
    SmartTv,
    Watch,
}

/// CSS-pixel viewport reported by the surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
}

/// What the core will speak on this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Capabilities {
    pub text: bool,
    pub actions: bool,
    pub status: bool,
}

/// How a surface should present a reply.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceMode {
    Glance,
    Panel,
    Full,
}

/// Where a reply came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplySource {
    Card,
    Local,
    Miss,
}

/// Risk named on an action prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Risk {
    Low,
    Medium,
    High,
}

/// Companion presence mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Idle,
    Listening,
    Thinking,
    Speaking,
}

/// OKLCH accent. Resting mark is `l=0.971`, `c=0.003`, `h=286`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccentOklch {
    pub l: f32,
    pub c: f32,
    pub h: f32,
}

impl AccentOklch {
    /// Neutral mark from the Galion empathy wash.
    pub const NEUTRAL: AccentOklch = AccentOklch {
        l: 0.971,
        c: 0.003,
        h: 286.0,
    };

    /// Heather empathy anchor.
    pub const EMPATHY: AccentOklch = AccentOklch {
        l: 0.72,
        c: 0.09,
        h: 310.0,
    };
}

/// Frames a surface sends to the companion core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClientFrame {
    Hello {
        surface: Surface,
        viewport: Viewport,
    },
    TextTurn {
        session_id: String,
        text: String,
    },
    ActionConfirm {
        action_id: String,
        approved: bool,
    },
    ResetSession,
    Ping,
}

/// Frames the companion core sends to a surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ServerFrame {
    Ready {
        capabilities: Capabilities,
    },
    Reply {
        text: String,
        surface_mode: SurfaceMode,
        source: ReplySource,
        card_id: Option<String>,
        provenance: Option<String>,
        latency_ms: u32,
    },
    ActionPrompt {
        action_id: String,
        summary: String,
        risk: Risk,
    },
    Status {
        mode: Mode,
        accent_oklch: AccentOklch,
    },
    Error {
        code: String,
        message: String,
    },
    Pong,
}

impl Viewport {
    pub fn validate(self) -> Result<(), ProtocolError> {
        if self.width == 0 || self.width > MAX_VIEWPORT {
            return Err(ProtocolError::InvalidField("viewport.width"));
        }
        if self.height == 0 || self.height > MAX_VIEWPORT {
            return Err(ProtocolError::InvalidField("viewport.height"));
        }
        Ok(())
    }
}

impl AccentOklch {
    pub fn validate(self) -> Result<(), ProtocolError> {
        if !self.l.is_finite() || self.l < 0.0 || self.l > 1.0 {
            return Err(ProtocolError::InvalidField("accent_oklch.l"));
        }
        if !self.c.is_finite() || self.c < 0.0 || self.c > 0.5 {
            return Err(ProtocolError::InvalidField("accent_oklch.c"));
        }
        if !self.h.is_finite() || self.h < 0.0 || self.h >= 360.0 {
            return Err(ProtocolError::InvalidField("accent_oklch.h"));
        }
        Ok(())
    }
}

impl ClientFrame {
    pub fn validate(&self) -> Result<(), ProtocolError> {
        match self {
            ClientFrame::Hello { viewport, .. } => viewport.validate(),
            ClientFrame::TextTurn { session_id, text } => {
                check_id(session_id, MAX_SESSION_ID_CHARS, "session_id")?;
                check_text(text, MAX_TEXT_BYTES, "text")
            }
            ClientFrame::ActionConfirm { action_id, .. } => {
                check_id(action_id, MAX_ACTION_ID_CHARS, "action_id")
            }
            ClientFrame::ResetSession | ClientFrame::Ping => Ok(()),
        }
    }
}

impl ServerFrame {
    pub fn validate(&self) -> Result<(), ProtocolError> {
        match self {
            ServerFrame::Ready { .. } | ServerFrame::Pong => Ok(()),
            ServerFrame::Reply {
                text,
                card_id,
                provenance,
                latency_ms,
                ..
            } => {
                check_text(text, MAX_TEXT_BYTES, "text")?;
                if let Some(id) = card_id {
                    check_id(id, MAX_CARD_ID_CHARS, "card_id")?;
                }
                if let Some(note) = provenance {
                    check_text(note, MAX_PROVENANCE_BYTES, "provenance")?;
                }
                if *latency_ms > LATENCY_MS_MAX {
                    return Err(ProtocolError::InvalidField("latency_ms"));
                }
                Ok(())
            }
            ServerFrame::ActionPrompt {
                action_id, summary, ..
            } => {
                check_id(action_id, MAX_ACTION_ID_CHARS, "action_id")?;
                check_text(summary, MAX_SUMMARY_BYTES, "summary")
            }
            ServerFrame::Status { accent_oklch, .. } => accent_oklch.validate(),
            ServerFrame::Error { code, message } => {
                check_code(code)?;
                check_text(message, MAX_MESSAGE_BYTES, "message")
            }
        }
    }
}

fn check_id(value: &str, max_chars: usize, field: &'static str) -> Result<(), ProtocolError> {
    if value.is_empty() || value.len() > max_chars {
        return Err(ProtocolError::InvalidField(field));
    }
    if !value
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'_' || b == b'-')
    {
        return Err(ProtocolError::InvalidField(field));
    }
    Ok(())
}

fn check_code(value: &str) -> Result<(), ProtocolError> {
    if value.is_empty() || value.len() > MAX_CODE_CHARS {
        return Err(ProtocolError::InvalidField("code"));
    }
    if !value
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err(ProtocolError::InvalidField("code"));
    }
    Ok(())
}

fn check_text(value: &str, max_bytes: usize, field: &'static str) -> Result<(), ProtocolError> {
    if value.is_empty() || value.len() > max_bytes {
        return Err(ProtocolError::InvalidField(field));
    }
    if value.as_bytes().contains(&0) {
        return Err(ProtocolError::InvalidField(field));
    }
    Ok(())
}
