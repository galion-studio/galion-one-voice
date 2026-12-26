// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs

//! Rejection reasons for a `galion-companion/1` frame.

use std::fmt;

/// Why a frame was refused. Display text is a short code, never a payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    Empty,
    TooLarge,
    NotUtf8,
    Json,
    NotObject,
    Schema,
    UnknownType,
    SecretKey,
    InvalidField(&'static str),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtocolError::Empty => f.write_str("empty frame"),
            ProtocolError::TooLarge => f.write_str("frame larger than 32768 bytes"),
            ProtocolError::NotUtf8 => f.write_str("frame is not utf-8"),
            ProtocolError::Json => f.write_str("frame is not json"),
            ProtocolError::NotObject => f.write_str("frame is not a json object"),
            ProtocolError::Schema => f.write_str("schema is not galion-companion/1"),
            ProtocolError::UnknownType => f.write_str("unknown frame type"),
            ProtocolError::SecretKey => f.write_str("frame carries a forbidden secret key"),
            ProtocolError::InvalidField(name) => write!(f, "invalid field {name}"),
        }
    }
}

impl std::error::Error for ProtocolError {}
