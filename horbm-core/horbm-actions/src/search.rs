// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Bounded filename search under an allowlisted root. Read-only.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{io_err, ActionError};
use crate::permission::{is_within, PermissionManifest};
use crate::{MAX_FIND_LIMIT, MAX_FIND_QUERY_BYTES, MAX_FIND_WALK};

/// One filename hit. `path` is canonical and stays under the search root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundFile {
    pub path: PathBuf,
}

/// Search `root` for filenames containing `query`, returning at most `limit`
/// hits. Directories named `.git` and `target` are skipped. Directory
/// symlinks are not followed.
pub fn find_files(
    manifest: &PermissionManifest,
    root: impl AsRef<Path>,
    query: &str,
    limit: usize,
) -> Result<Vec<FoundFile>, ActionError> {
    let query = check_query(query)?;
    if limit == 0 || limit > MAX_FIND_LIMIT {
        return Err(ActionError::InvalidLimit { limit });
    }
    let root = manifest.resolve_inside(root.as_ref())?;
    if !root.is_dir() {
        return Err(ActionError::RootUnavailable { path: root });
    }

    let needle = query.to_lowercase();
    let mut hits = Vec::new();
    let mut walked = 0usize;
    let mut stack = vec![root.clone()];

    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(source) => {
                if dir == root {
                    return Err(io_err(&dir, source));
                }
                continue;
            }
        };
        for entry in entries {
            walked = walked.saturating_add(1);
            if walked > MAX_FIND_WALK {
                return Ok(hits);
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => continue,
            };
            let path = entry.path();
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(_) => continue,
            };
            if file_type.is_symlink() {
                continue;
            }
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if file_type.is_dir() {
                if name == ".git" || name == "target" {
                    continue;
                }
                let canon = match fs::canonicalize(&path) {
                    Ok(canon) => canon,
                    Err(_) => continue,
                };
                if !is_within(&canon, &root) || !manifest.contains(&canon) {
                    continue;
                }
                stack.push(canon);
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            if name.to_lowercase().contains(&needle) {
                let canon = match fs::canonicalize(&path) {
                    Ok(canon) => canon,
                    Err(_) => continue,
                };
                if is_within(&canon, &root) && manifest.contains(&canon) {
                    hits.push(FoundFile { path: canon });
                    if hits.len() >= limit {
                        return Ok(hits);
                    }
                }
            }
        }
    }
    Ok(hits)
}

fn check_query(query: &str) -> Result<&str, ActionError> {
    let query = query.trim();
    if query.is_empty() {
        return Err(ActionError::InvalidQuery {
            reason: "query is empty",
        });
    }
    if query.len() > MAX_FIND_QUERY_BYTES {
        return Err(ActionError::InvalidQuery {
            reason: "query is too long",
        });
    }
    if query.contains('/') || query.contains('\\') || query.contains('\0') || query.contains("..")
    {
        return Err(ActionError::InvalidQuery {
            reason: "query must be a filename fragment",
        });
    }
    Ok(query)
}
