// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Real host snapshot from `/proc`. Missing files are errors.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{host_parse, host_read, ActionError};
use crate::permission::{is_within, PermissionManifest};

/// Default Linux/WSL sources. Tests pass fixture paths instead.
pub const UPTIME_PATH: &str = "/proc/uptime";
pub const MEMINFO_PATH: &str = "/proc/meminfo";
pub const MOUNTS_PATH: &str = "/proc/mounts";

/// One mount that hosts an allowlisted root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MountInfo {
    pub device: String,
    pub mount_point: PathBuf,
    pub fstype: String,
}

/// Real uptime, memory, and allowlisted mounts.
#[derive(Clone, Debug, PartialEq)]
pub struct DiskAndUptime {
    /// First field of `/proc/uptime`, seconds since boot.
    pub uptime_secs: f64,
    pub mem_total_kb: u64,
    pub mem_available_kb: u64,
    pub mem_free_kb: u64,
    pub mounts: Vec<MountInfo>,
}

/// Read `/proc/uptime`, `/proc/meminfo`, and `/proc/mounts`.
///
/// Mount rows are kept only when they host an allowlisted root. Disk free
/// bytes are not invented: this crate reports the mount identity from
/// `/proc/mounts` and the memory figures from `/proc/meminfo`.
pub fn disk_and_uptime(manifest: &PermissionManifest) -> Result<DiskAndUptime, ActionError> {
    disk_and_uptime_from(
        manifest,
        Path::new(UPTIME_PATH),
        Path::new(MEMINFO_PATH),
        Path::new(MOUNTS_PATH),
    )
}

/// Same snapshot, reading the three host files from the given paths.
pub fn disk_and_uptime_from(
    manifest: &PermissionManifest,
    uptime_path: &Path,
    meminfo_path: &Path,
    mounts_path: &Path,
) -> Result<DiskAndUptime, ActionError> {
    let uptime_text =
        fs::read_to_string(uptime_path).map_err(|source| host_read(uptime_path, source))?;
    let meminfo_text =
        fs::read_to_string(meminfo_path).map_err(|source| host_read(meminfo_path, source))?;
    let mounts_text =
        fs::read_to_string(mounts_path).map_err(|source| host_read(mounts_path, source))?;

    let uptime_secs = parse_uptime(uptime_path, &uptime_text)?;
    let (mem_total_kb, mem_available_kb, mem_free_kb) = parse_meminfo(meminfo_path, &meminfo_text)?;
    let mounts = filter_mounts(manifest, parse_mounts(mounts_path, &mounts_text)?);

    Ok(DiskAndUptime {
        uptime_secs,
        mem_total_kb,
        mem_available_kb,
        mem_free_kb,
        mounts,
    })
}

pub(crate) fn parse_uptime(path: &Path, text: &str) -> Result<f64, ActionError> {
    let first = text
        .split_whitespace()
        .next()
        .ok_or_else(|| host_parse(path, "uptime file is empty"))?;
    let value: f64 = first
        .parse()
        .map_err(|_| host_parse(path, format!("uptime is not a number: {first}")))?;
    if !value.is_finite() || value < 0.0 {
        return Err(host_parse(path, format!("uptime out of range: {value}")));
    }
    Ok(value)
}

pub(crate) fn parse_meminfo(path: &Path, text: &str) -> Result<(u64, u64, u64), ActionError> {
    let mut total = None;
    let mut available = None;
    let mut free = None;
    for line in text.lines() {
        if let Some(kb) = meminfo_kb(line, "MemTotal:") {
            total = Some(kb);
        } else if let Some(kb) = meminfo_kb(line, "MemAvailable:") {
            available = Some(kb);
        } else if let Some(kb) = meminfo_kb(line, "MemFree:") {
            free = Some(kb);
        }
    }
    let mem_total_kb = total.ok_or_else(|| host_parse(path, "MemTotal missing"))?;
    let mem_free_kb = free.ok_or_else(|| host_parse(path, "MemFree missing"))?;
    let mem_available_kb = available.unwrap_or(mem_free_kb);
    if mem_total_kb == 0 {
        return Err(host_parse(path, "MemTotal is 0"));
    }
    Ok((mem_total_kb, mem_available_kb, mem_free_kb))
}

fn meminfo_kb(line: &str, key: &str) -> Option<u64> {
    let rest = line.strip_prefix(key)?;
    let number = rest.split_whitespace().next()?;
    number.parse().ok()
}

pub(crate) fn parse_mounts(path: &Path, text: &str) -> Result<Vec<MountInfo>, ActionError> {
    let mut mounts = Vec::new();
    for (lineno, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let device = parts
            .next()
            .ok_or_else(|| host_parse(path, format!("mount line {} missing device", lineno + 1)))?;
        let mount_raw = parts.next().ok_or_else(|| {
            host_parse(path, format!("mount line {} missing mount point", lineno + 1))
        })?;
        let fstype = parts
            .next()
            .ok_or_else(|| host_parse(path, format!("mount line {} missing fstype", lineno + 1)))?;
        mounts.push(MountInfo {
            device: unescape_mount(device),
            mount_point: PathBuf::from(unescape_mount(mount_raw)),
            fstype: fstype.to_string(),
        });
    }
    Ok(mounts)
}

fn filter_mounts(manifest: &PermissionManifest, mounts: Vec<MountInfo>) -> Vec<MountInfo> {
    let mut kept = Vec::new();
    for root in manifest.roots() {
        if let Some(best) = longest_mount_for(root, &mounts) {
            if !kept.iter().any(|m: &MountInfo| m.mount_point == best.mount_point) {
                kept.push(best.clone());
            }
        }
    }
    kept
}

fn longest_mount_for<'a>(root: &Path, mounts: &'a [MountInfo]) -> Option<&'a MountInfo> {
    let mut best: Option<&MountInfo> = None;
    for mount in mounts {
        if is_within(root, &mount.mount_point) {
            let longer = match best {
                None => true,
                Some(current) => {
                    mount.mount_point.as_os_str().len() > current.mount_point.as_os_str().len()
                }
            };
            if longer {
                best = Some(mount);
            }
        }
    }
    best
}

fn unescape_mount(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            let o1 = chars.next();
            let o2 = chars.next();
            let o3 = chars.next();
            if let (Some(a), Some(b), Some(d)) = (o1, o2, o3) {
                let oct = [a, b, d];
                if oct.iter().all(|ch| ('0'..='7').contains(ch)) {
                    let digits: String = oct.iter().collect();
                    if let Ok(value) = u8::from_str_radix(&digits, 8) {
                        out.push(value as char);
                        continue;
                    }
                }
                out.push('\\');
                out.push(a);
                out.push(b);
                out.push(d);
                continue;
            }
            out.push('\\');
            if let Some(a) = o1 {
                out.push(a);
            }
            if let Some(b) = o2 {
                out.push(b);
            }
            if let Some(d) = o3 {
                out.push(d);
            }
            continue;
        }
        out.push(c);
    }
    out
}
