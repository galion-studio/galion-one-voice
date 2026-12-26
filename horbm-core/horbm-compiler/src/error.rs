// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs

use std::fmt;
use std::io;
use std::path::PathBuf;

/// Compiler and pack-reader errors. Messages name the file or field.
#[derive(Debug)]
pub enum Error {
    Io { path: PathBuf, source: io::Error },
    Json { path: PathBuf, message: String },
    Invalid(String),
    BadMagic,
    UnsupportedVersion(u16),
    Truncated { need: usize, have: usize },
    Checksum,
    BadLayout(String),
}

impl Error {
    pub fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            path: path.into(),
            source,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(f, "{}: {source}", path.display()),
            Self::Json { path, message } => write!(f, "{}: {message}", path.display()),
            Self::Invalid(message) | Self::BadLayout(message) => write!(f, "{message}"),
            Self::BadMagic => write!(f, "not a HORBM pack (magic HORBM\\x01 missing)"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported .horbm version {v}"),
            Self::Truncated { need, have } => {
                write!(f, "truncated .horbm pack: need {need} bytes, have {have}")
            }
            Self::Checksum => write!(f, ".horbm SHA-256 checksum mismatch"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

impl From<Error> for io::Error {
    fn from(value: Error) -> Self {
        io::Error::new(io::ErrorKind::InvalidData, value)
    }
}
