// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Errors from opening, verifying, or dumping a pack.

use std::fmt;
use std::io;
use std::path::Path;

/// Why a pack or dump was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecompileError {
    Io { path: String, message: String },
    UnknownFormat { path: String },
    BadMagic { got: String },
    UnsupportedVersion(u16),
    BadFlags(u32),
    Truncated { need: usize, have: usize },
    BadLayout(String),
    ChecksumMismatch { stored: String, computed: String },
    BadUtf8 { field: &'static str, index: usize },
    EmptyId { index: usize },
    DuplicateId(String),
    Json { line: usize, message: String },
    Usage(String),
}

impl DecompileError {
    pub fn io(path: impl AsRef<Path>, err: io::Error) -> Self {
        Self::Io {
            path: path.as_ref().display().to_string(),
            message: err.to_string(),
        }
    }
}

impl fmt::Display for DecompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => write!(f, "{path}: {message}"),
            Self::UnknownFormat { path } => {
                write!(f, "{path}: not a .horbm pack, replies.pack, or JSONL dump")
            }
            Self::BadMagic { got } => write!(f, "magic is {got}, expected HORBM\\x01 or HREP"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported pack version {v}"),
            Self::BadFlags(flags) => write!(f, "unsupported pack flags {flags}"),
            Self::Truncated { need, have } => {
                write!(f, "truncated: need {need} bytes, have {have}")
            }
            Self::BadLayout(msg) => write!(f, "bad layout: {msg}"),
            Self::ChecksumMismatch { stored, computed } => {
                write!(f, "checksum mismatch: stored {stored}, computed {computed}")
            }
            Self::BadUtf8 { field, index } => {
                write!(f, "record {index} {field} is not utf-8")
            }
            Self::EmptyId { index } => write!(f, "record {index} id is empty"),
            Self::DuplicateId(id) => write!(f, "duplicate record id {id}"),
            Self::Json { line, message } => write!(f, "json line {line}: {message}"),
            Self::Usage(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for DecompileError {}
