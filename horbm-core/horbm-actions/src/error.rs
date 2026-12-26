// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Honest errors. A missing OS file is an error, never a made-up metric.

use std::fmt;
use std::io;
use std::path::PathBuf;

/// Failure from a permission check, a bounded search, a note append, or a
/// real OS read.
#[derive(Debug)]
pub enum ActionError {
    /// The path is `/`, empty, or otherwise not allowed as a root.
    ForbiddenRoot { path: PathBuf },
    /// The path is outside every allowlisted root.
    NotAllowlisted { path: PathBuf },
    /// A root on the manifest is missing or is not a directory.
    RootUnavailable { path: PathBuf },
    /// The search query is empty, too long, or contains a path separator.
    InvalidQuery { reason: &'static str },
    /// `limit` is 0 or above [`crate::MAX_FIND_LIMIT`].
    InvalidLimit { limit: usize },
    /// Note text is empty, too long, or contains a newline or NUL.
    InvalidNote { reason: &'static str },
    /// The notes path exists and is not a regular file, or is a symlink.
    NotesPathRefused { path: PathBuf },
    /// A required `/proc` or timezone file could not be read.
    HostRead { path: PathBuf, source: io::Error },
    /// A host file was readable but did not contain the expected real data.
    HostParse { path: PathBuf, reason: String },
    /// Local timezone data is missing, so local time is not reported as UTC.
    LocalTimeUnavailable { reason: String },
    /// Filesystem error while searching or appending.
    Io { path: PathBuf, source: io::Error },
}

impl fmt::Display for ActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ForbiddenRoot { path } => {
                write!(f, "forbidden root {}", path.display())
            }
            Self::NotAllowlisted { path } => {
                write!(f, "path not allowlisted: {}", path.display())
            }
            Self::RootUnavailable { path } => {
                write!(f, "allowlisted root unavailable: {}", path.display())
            }
            Self::InvalidQuery { reason } => write!(f, "invalid query: {reason}"),
            Self::InvalidLimit { limit } => write!(f, "invalid find limit: {limit}"),
            Self::InvalidNote { reason } => write!(f, "invalid note: {reason}"),
            Self::NotesPathRefused { path } => {
                write!(f, "notes path refused: {}", path.display())
            }
            Self::HostRead { path, source } => {
                write!(f, "host read failed {}: {source}", path.display())
            }
            Self::HostParse { path, reason } => {
                write!(f, "host parse failed {}: {reason}", path.display())
            }
            Self::LocalTimeUnavailable { reason } => {
                write!(f, "local time unavailable: {reason}")
            }
            Self::Io { path, source } => {
                write!(f, "io error {}: {source}", path.display())
            }
        }
    }
}

impl std::error::Error for ActionError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::HostRead { source, .. } | Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

pub(crate) fn io_err(path: impl Into<PathBuf>, source: io::Error) -> ActionError {
    ActionError::Io {
        path: path.into(),
        source,
    }
}

pub(crate) fn host_read(path: impl Into<PathBuf>, source: io::Error) -> ActionError {
    ActionError::HostRead {
        path: path.into(),
        source,
    }
}

pub(crate) fn host_parse(path: impl Into<PathBuf>, reason: impl Into<String>) -> ActionError {
    ActionError::HostParse {
        path: path.into(),
        reason: reason.into(),
    }
}
