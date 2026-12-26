// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Append-only local notes. Existing bytes are never truncated.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::error::{io_err, ActionError};
use crate::permission::PermissionManifest;
use crate::time::{local_time, LocalTime};
use crate::MAX_NOTE_BYTES;

/// Fixed notes filename written inside an allowlisted directory.
pub const NOTES_FILE_NAME: &str = "horbm-notes.txt";

/// Result of one append. `created` is true only when the notes file did not
/// exist before this call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteAppend {
    pub path: PathBuf,
    pub line: String,
    pub created: bool,
}

/// Append one timestamped line to `{dir}/horbm-notes.txt`.
///
/// `dir` must sit inside an allowlisted root. The file is opened in append
/// mode. This function never truncates and never deletes.
pub fn local_note_append(
    manifest: &PermissionManifest,
    dir: impl AsRef<Path>,
    text: &str,
) -> Result<NoteAppend, ActionError> {
    let stamp = local_time()?;
    local_note_append_at(manifest, dir, text, &stamp)
}

/// Same append, using a caller-supplied timestamp. Tests pass a fixture clock
/// so they do not depend on `/etc/localtime`. Production uses [`local_note_append`].
pub fn local_note_append_at(
    manifest: &PermissionManifest,
    dir: impl AsRef<Path>,
    text: &str,
    stamp: &LocalTime,
) -> Result<NoteAppend, ActionError> {
    let text = check_note(text)?;
    let dir = manifest.resolve_inside(dir.as_ref())?;
    if !dir.is_dir() {
        return Err(ActionError::RootUnavailable { path: dir });
    }
    let path = dir.join(NOTES_FILE_NAME);
    if !manifest.contains(&dir) {
        return Err(ActionError::NotAllowlisted { path });
    }

    let created = match fs::symlink_metadata(&path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() || !meta.is_file() {
                return Err(ActionError::NotesPathRefused { path });
            }
            false
        }
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => true,
        Err(source) => return Err(io_err(&path, source)),
    };

    let line = format!("{}\t{text}", stamp.iso8601);
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|source| io_err(&path, source))?;
    writeln!(file, "{line}").map_err(|source| io_err(&path, source))?;
    file.flush().map_err(|source| io_err(&path, source))?;

    Ok(NoteAppend {
        path,
        line,
        created,
    })
}

fn check_note(text: &str) -> Result<&str, ActionError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(ActionError::InvalidNote {
            reason: "note is empty",
        });
    }
    if text.len() > MAX_NOTE_BYTES {
        return Err(ActionError::InvalidNote {
            reason: "note is too long",
        });
    }
    if text.contains('\n') || text.contains('\r') || text.contains('\0') {
        return Err(ActionError::InvalidNote {
            reason: "note must be a single line",
        });
    }
    Ok(text)
}
