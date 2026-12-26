// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Allowlisted roots. Search and notes stay inside these directories.

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::error::{io_err, ActionError};

/// WSL path of the Galion tree on Maciej's laptop (`G:\galion`).
pub const LAPTOP_GALION_ROOT: &str = "/mnt/g/galion";

/// Explicit allowlist for file search and note append.
///
/// Roots are canonicalized at construction. `/` is never accepted. A missing
/// root is an error: the manifest does not invent a directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PermissionManifest {
    roots: Vec<PathBuf>,
}

impl PermissionManifest {
    /// Build a manifest from existing directories. Each root is canonicalized.
    pub fn new<I, P>(roots: I) -> Result<Self, ActionError>
    where
        I: IntoIterator<Item = P>,
        P: AsRef<Path>,
    {
        let mut canonical = Vec::new();
        for root in roots {
            let root = root.as_ref();
            reject_forbidden_root(root)?;
            let canon = fs::canonicalize(root).map_err(|_| ActionError::RootUnavailable {
                path: root.to_path_buf(),
            })?;
            reject_forbidden_root(&canon)?;
            if !canon.is_dir() {
                return Err(ActionError::RootUnavailable {
                    path: canon,
                });
            }
            if !canonical.iter().any(|existing| existing == &canon) {
                canonical.push(canon);
            }
        }
        if canonical.is_empty() {
            return Err(ActionError::ForbiddenRoot {
                path: PathBuf::from(""),
            });
        }
        Ok(Self { roots: canonical })
    }

    /// Manifest for the laptop Galion tree. Fails if `/mnt/g/galion` is absent.
    pub fn laptop_wsl() -> Result<Self, ActionError> {
        Self::new([LAPTOP_GALION_ROOT])
    }

    /// Canonical allowlisted roots.
    pub fn roots(&self) -> &[PathBuf] {
        &self.roots
    }

    /// Canonicalize `path` and require it to sit inside an allowlisted root.
    pub fn resolve_inside(&self, path: &Path) -> Result<PathBuf, ActionError> {
        reject_forbidden_root(path)?;
        let canon = fs::canonicalize(path).map_err(|source| io_err(path, source))?;
        reject_forbidden_root(&canon)?;
        if self.contains(&canon) {
            Ok(canon)
        } else {
            Err(ActionError::NotAllowlisted { path: canon })
        }
    }

    /// True when `path` is equal to or under one canonical allowlisted root.
    pub fn contains(&self, path: &Path) -> bool {
        self.roots.iter().any(|root| is_within(path, root))
    }
}

/// `/` and empty paths are never roots. A path that is only `..` is refused.
pub(crate) fn reject_forbidden_root(path: &Path) -> Result<(), ActionError> {
    if path.as_os_str().is_empty() {
        return Err(ActionError::ForbiddenRoot {
            path: path.to_path_buf(),
        });
    }
    if path == Path::new("/") {
        return Err(ActionError::ForbiddenRoot {
            path: path.to_path_buf(),
        });
    }
    let mut saw_normal = false;
    for component in path.components() {
        match component {
            Component::Normal(_) => saw_normal = true,
            Component::ParentDir => {
                return Err(ActionError::ForbiddenRoot {
                    path: path.to_path_buf(),
                });
            }
            Component::RootDir | Component::Prefix(_) | Component::CurDir => {}
        }
    }
    if path.is_absolute() && !saw_normal {
        return Err(ActionError::ForbiddenRoot {
            path: path.to_path_buf(),
        });
    }
    Ok(())
}

/// Component-aware containment. `/mnt/g/galion-evil` is not under `/mnt/g/galion`.
pub(crate) fn is_within(path: &Path, root: &Path) -> bool {
    path == root || path.starts_with(root)
}
