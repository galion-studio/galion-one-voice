// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs

//! Encode and decode helpers with size checks.

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::error::ProtocolError;
use crate::limits::{FORBIDDEN_KEYS, MAX_FRAME_BYTES, SCHEMA};
use crate::types::{ClientFrame, ServerFrame};

const CLIENT_TYPES: &[&str] = &[
    "hello",
    "text_turn",
    "action_confirm",
    "reset_session",
    "ping",
];

const SERVER_TYPES: &[&str] = &[
    "ready",
    "reply",
    "action_prompt",
    "status",
    "error",
    "pong",
];

/// Serialize a client frame to a JSON text message.
pub fn encode_client(frame: &ClientFrame) -> Result<String, ProtocolError> {
    frame.validate()?;
    encode_frame(frame)
}

/// Serialize a server frame to a JSON text message.
pub fn encode_server(frame: &ServerFrame) -> Result<String, ProtocolError> {
    frame.validate()?;
    encode_frame(frame)
}

/// Parse a client JSON text message.
pub fn decode_client(raw: &str) -> Result<ClientFrame, ProtocolError> {
    decode_frame(raw, CLIENT_TYPES)
}

/// Parse a server JSON text message.
pub fn decode_server(raw: &str) -> Result<ServerFrame, ProtocolError> {
    decode_frame(raw, SERVER_TYPES)
}

/// Serialize a client frame to UTF-8 bytes.
pub fn encode_client_bytes(frame: &ClientFrame) -> Result<Vec<u8>, ProtocolError> {
    encode_client(frame).map(String::into_bytes)
}

/// Serialize a server frame to UTF-8 bytes.
pub fn encode_server_bytes(frame: &ServerFrame) -> Result<Vec<u8>, ProtocolError> {
    encode_server(frame).map(String::into_bytes)
}

/// Parse a client frame from UTF-8 bytes.
pub fn decode_client_bytes(raw: &[u8]) -> Result<ClientFrame, ProtocolError> {
    decode_client(utf8(raw)?)
}

/// Parse a server frame from UTF-8 bytes.
pub fn decode_server_bytes(raw: &[u8]) -> Result<ServerFrame, ProtocolError> {
    decode_server(utf8(raw)?)
}

fn utf8(raw: &[u8]) -> Result<&str, ProtocolError> {
    if raw.is_empty() {
        return Err(ProtocolError::Empty);
    }
    if raw.len() > MAX_FRAME_BYTES {
        return Err(ProtocolError::TooLarge);
    }
    std::str::from_utf8(raw).map_err(|_| ProtocolError::NotUtf8)
}

fn encode_frame<T: Serialize>(frame: &T) -> Result<String, ProtocolError> {
    let mut value = serde_json::to_value(frame).map_err(|_| ProtocolError::Json)?;
    let obj = value.as_object_mut().ok_or(ProtocolError::NotObject)?;
    obj.insert("schema".into(), Value::String(SCHEMA.into()));
    reject_secret_keys(&Value::Object(obj.clone()))?;
    let raw = serde_json::to_string(&value).map_err(|_| ProtocolError::Json)?;
    check_size(raw.as_bytes())?;
    Ok(raw)
}

fn decode_frame<T: DeserializeOwned + Validate>(
    raw: &str,
    allowed: &[&str],
) -> Result<T, ProtocolError> {
    check_size(raw.as_bytes())?;
    if raw.is_empty() {
        return Err(ProtocolError::Empty);
    }
    let mut value: Value = serde_json::from_str(raw).map_err(|_| ProtocolError::Json)?;
    reject_secret_keys(&value)?;
    let obj = value.as_object_mut().ok_or(ProtocolError::NotObject)?;
    match obj.remove("schema") {
        Some(Value::String(schema)) if schema == SCHEMA => {}
        _ => return Err(ProtocolError::Schema),
    }
    match obj.get("type").and_then(Value::as_str) {
        Some(kind) if allowed.contains(&kind) => {}
        _ => return Err(ProtocolError::UnknownType),
    }
    let frame: T =
        serde_json::from_value(Value::Object(obj.clone())).map_err(|_| ProtocolError::Json)?;
    frame.validate()?;
    Ok(frame)
}

trait Validate {
    fn validate(&self) -> Result<(), ProtocolError>;
}

impl Validate for ClientFrame {
    fn validate(&self) -> Result<(), ProtocolError> {
        ClientFrame::validate(self)
    }
}

impl Validate for ServerFrame {
    fn validate(&self) -> Result<(), ProtocolError> {
        ServerFrame::validate(self)
    }
}

fn check_size(raw: &[u8]) -> Result<(), ProtocolError> {
    if raw.is_empty() {
        return Err(ProtocolError::Empty);
    }
    if raw.len() > MAX_FRAME_BYTES {
        return Err(ProtocolError::TooLarge);
    }
    Ok(())
}

fn reject_secret_keys(value: &Value) -> Result<(), ProtocolError> {
    match value {
        Value::Object(map) => reject_secret_map(map),
        Value::Array(items) => {
            for item in items {
                reject_secret_keys(item)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn reject_secret_map(map: &Map<String, Value>) -> Result<(), ProtocolError> {
    for (key, child) in map {
        if FORBIDDEN_KEYS
            .iter()
            .any(|forbidden| key.eq_ignore_ascii_case(forbidden))
        {
            return Err(ProtocolError::SecretKey);
        }
        reject_secret_keys(child)?;
    }
    Ok(())
}
