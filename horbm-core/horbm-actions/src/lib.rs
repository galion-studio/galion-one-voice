// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Safe, read-first local OS action handlers.
//!
//! Every filesystem action stays inside a [`PermissionManifest`]. Search never
//! walks `/`. Notes are append-only. Clock, uptime, and memory come from the
//! real host; a missing source is an [`ActionError`], never a made-up number.
//!
//! Handlers:
//! - [`local_time`] — local system clock from `/etc/localtime`
//! - [`disk_and_uptime`] — `/proc/uptime`, `/proc/meminfo`, allowlisted mounts
//! - [`find_files`] — bounded filename search, skipping `.git` and `target`
//! - [`local_note_append`] — timestamped append to `horbm-notes.txt`
//!
//! Pure Rust stdlib. No shell. No delete. CPU, local-first.

#![forbid(unsafe_code)]

mod error;
mod host;
mod notes;
mod permission;
mod search;
mod time;

pub use error::ActionError;
pub use host::{
    disk_and_uptime, disk_and_uptime_from, DiskAndUptime, MountInfo, MEMINFO_PATH, MOUNTS_PATH,
    UPTIME_PATH,
};
pub use notes::{local_note_append, local_note_append_at, NoteAppend, NOTES_FILE_NAME};
pub use permission::{PermissionManifest, LAPTOP_GALION_ROOT};
pub use search::{find_files, FoundFile};
pub use time::{local_time, local_time_from, LocalTime, LOCALTIME_PATH};

/// Hard cap on `find_files` results.
pub const MAX_FIND_LIMIT: usize = 100;
/// Hard cap on directory entries visited in one search.
pub const MAX_FIND_WALK: usize = 20_000;
/// Hard cap on a filename query, in bytes.
pub const MAX_FIND_QUERY_BYTES: usize = 128;
/// Hard cap on one note body, in bytes.
pub const MAX_NOTE_BYTES: usize = 4_096;

/// Bound handlers to one manifest.
#[derive(Clone, Debug)]
pub struct Actions {
    manifest: PermissionManifest,
}

impl Actions {
    pub fn new(manifest: PermissionManifest) -> Self {
        Self { manifest }
    }

    pub fn manifest(&self) -> &PermissionManifest {
        &self.manifest
    }

    pub fn local_time(&self) -> Result<LocalTime, ActionError> {
        local_time()
    }

    pub fn disk_and_uptime(&self) -> Result<DiskAndUptime, ActionError> {
        disk_and_uptime(&self.manifest)
    }

    pub fn find_files(
        &self,
        root: impl AsRef<std::path::Path>,
        query: &str,
        limit: usize,
    ) -> Result<Vec<FoundFile>, ActionError> {
        find_files(&self.manifest, root, query, limit)
    }

    pub fn local_note_append(
        &self,
        dir: impl AsRef<std::path::Path>,
        text: &str,
    ) -> Result<NoteAppend, ActionError> {
        local_note_append(&self.manifest, dir, text)
    }
}
