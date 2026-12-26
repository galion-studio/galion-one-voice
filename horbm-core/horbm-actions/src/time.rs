// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Local clock. Offset comes from the host timezone file, not from a guess.

use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{host_parse, host_read, ActionError};

/// Default Linux/WSL timezone file.
pub const LOCALTIME_PATH: &str = "/etc/localtime";

/// One reading of the local system clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalTime {
    /// Seconds since Unix epoch, UTC.
    pub unix_secs: i64,
    /// Local offset east of UTC, in seconds, at `unix_secs`.
    pub offset_secs: i32,
    /// `YYYY-MM-DDTHH:MM:SS±HH:MM` in local time.
    pub iso8601: String,
}

/// Read the real local clock using `/etc/localtime`.
pub fn local_time() -> Result<LocalTime, ActionError> {
    local_time_from(Path::new(LOCALTIME_PATH))
}

/// Read the real local clock using `localtime_path` as the TZif file.
pub fn local_time_from(localtime_path: &Path) -> Result<LocalTime, ActionError> {
    let unix_secs = unix_now()?;
    let bytes = fs::read(localtime_path).map_err(|source| host_read(localtime_path, source))?;
    let offset_secs = tzif_offset_at(&bytes, unix_secs).map_err(|reason| {
        ActionError::LocalTimeUnavailable {
            reason: format!("{}: {reason}", localtime_path.display()),
        }
    })?;
    let iso8601 = format_iso8601(unix_secs, offset_secs).map_err(|reason| {
        host_parse(localtime_path, reason)
    })?;
    Ok(LocalTime {
        unix_secs,
        offset_secs,
        iso8601,
    })
}

fn unix_now() -> Result<i64, ActionError> {
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| ActionError::LocalTimeUnavailable {
            reason: "system clock is before Unix epoch".to_string(),
        })?;
    i64::try_from(duration.as_secs()).map_err(|_| ActionError::LocalTimeUnavailable {
        reason: "system clock seconds do not fit in i64".to_string(),
    })
}

/// Format UTC seconds plus a local offset as ISO-8601 with numeric offset.
pub(crate) fn format_iso8601(unix_secs: i64, offset_secs: i32) -> Result<String, String> {
    let local = unix_secs
        .checked_add(i64::from(offset_secs))
        .ok_or_else(|| "local timestamp overflow".to_string())?;
    let days = local.div_euclid(86_400);
    let tod = local.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = tod / 3_600;
    let minute = (tod % 3_600) / 60;
    let second = tod % 60;
    let sign = if offset_secs >= 0 { '+' } else { '-' };
    let abs = offset_secs.unsigned_abs();
    let off_h = abs / 3_600;
    let off_m = (abs % 3_600) / 60;
    Ok(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{sign}{off_h:02}:{off_m:02}"
    ))
}

/// Howard Hinnant civil-from-days. `days` is days since 1970-01-01.
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m as u32, d as u32)
}

/// Offset east of UTC at `unix_secs` from a TZif file.
pub(crate) fn tzif_offset_at(bytes: &[u8], unix_secs: i64) -> Result<i32, String> {
    if bytes.len() < 44 {
        return Err("tzif header truncated".to_string());
    }
    if &bytes[0..4] != b"TZif" {
        return Err("not a tzif file".to_string());
    }
    let version = bytes[4];
    let v1 = parse_block(bytes, 0, false)?;
    if version == 0 {
        return offset_from_block(&v1, unix_secs);
    }
    if version != b'2' && version != b'3' && version != b'4' {
        return Err(format!("unsupported tzif version {version}"));
    }
    let v2_at = 44 + v1.data_len;
    if bytes.len() < v2_at + 44 {
        return Err("tzif v2 header truncated".to_string());
    }
    if &bytes[v2_at..v2_at + 4] != b"TZif" {
        return Err("tzif v2 magic missing".to_string());
    }
    let v2 = parse_block(bytes, v2_at, true)?;
    offset_from_block(&v2, unix_secs)
}

struct TzifBlock {
    transitions: Vec<i64>,
    type_index: Vec<u8>,
    offsets: Vec<i32>,
    data_len: usize,
}

fn parse_block(bytes: &[u8], header_at: usize, sixty_four: bool) -> Result<TzifBlock, String> {
    if bytes.len() < header_at + 44 {
        return Err("tzif header truncated".to_string());
    }
    if &bytes[header_at..header_at + 4] != b"TZif" {
        return Err("not a tzif file".to_string());
    }
    let counts_at = header_at + 20;
    let ttisutcnt = read_count(bytes, counts_at)?;
    let ttisstdcnt = read_count(bytes, counts_at + 4)?;
    let leapcnt = read_count(bytes, counts_at + 8)?;
    let timecnt = read_count(bytes, counts_at + 12)?;
    let typecnt = read_count(bytes, counts_at + 16)?;
    let charcnt = read_count(bytes, counts_at + 20)?;
    if typecnt == 0 {
        return Err("tzif typecnt is 0".to_string());
    }
    let time_size = if sixty_four { 8 } else { 4 };
    let leap_size = if sixty_four { 12 } else { 8 };
    let data_at = header_at + 44;
    let mut at = data_at;
    let trans_bytes = timecnt
        .checked_mul(time_size)
        .ok_or_else(|| "tzif timecnt overflow".to_string())?;
    need(bytes, at, trans_bytes)?;
    let mut transitions = Vec::with_capacity(timecnt);
    for i in 0..timecnt {
        let t = if sixty_four {
            read_i64(bytes, at + i * 8)?
        } else {
            i64::from(read_i32(bytes, at + i * 4)?)
        };
        transitions.push(t);
    }
    at += trans_bytes;
    need(bytes, at, timecnt)?;
    let type_index = bytes[at..at + timecnt].to_vec();
    at += timecnt;
    let type_bytes = typecnt
        .checked_mul(6)
        .ok_or_else(|| "tzif typecnt overflow".to_string())?;
    need(bytes, at, type_bytes)?;
    let mut offsets = Vec::with_capacity(typecnt);
    for i in 0..typecnt {
        offsets.push(read_i32(bytes, at + i * 6)?);
        let abbrind = bytes[at + i * 6 + 5] as usize;
        if abbrind >= charcnt && charcnt > 0 {
            return Err("tzif abbreviation index out of range".to_string());
        }
    }
    at += type_bytes;
    need(bytes, at, charcnt)?;
    at += charcnt;
    let leap_bytes = leapcnt
        .checked_mul(leap_size)
        .ok_or_else(|| "tzif leapcnt overflow".to_string())?;
    need(bytes, at, leap_bytes)?;
    at += leap_bytes;
    need(bytes, at, ttisstdcnt)?;
    at += ttisstdcnt;
    need(bytes, at, ttisutcnt)?;
    at += ttisutcnt;
    let data_len = at - data_at;
    for idx in &type_index {
        if usize::from(*idx) >= typecnt {
            return Err("tzif transition type out of range".to_string());
        }
    }
    Ok(TzifBlock {
        transitions,
        type_index,
        offsets,
        data_len,
    })
}

fn offset_from_block(block: &TzifBlock, unix_secs: i64) -> Result<i32, String> {
    if block.offsets.is_empty() {
        return Err("tzif has no offsets".to_string());
    }
    if block.transitions.is_empty() {
        return Ok(block.offsets[0]);
    }
    let mut chosen = 0usize;
    let mut found = false;
    for (i, transition) in block.transitions.iter().enumerate() {
        if *transition <= unix_secs {
            chosen = i;
            found = true;
        } else {
            break;
        }
    }
    if !found {
        return Ok(block.offsets[0]);
    }
    let ty = usize::from(block.type_index[chosen]);
    block
        .offsets
        .get(ty)
        .copied()
        .ok_or_else(|| "tzif chosen type missing".to_string())
}

fn need(bytes: &[u8], at: usize, len: usize) -> Result<(), String> {
    if at.checked_add(len).map(|end| end <= bytes.len()).unwrap_or(false) {
        Ok(())
    } else {
        Err("tzif body truncated".to_string())
    }
}

fn read_count(bytes: &[u8], at: usize) -> Result<usize, String> {
    let value = read_i32(bytes, at)?;
    if value < 0 {
        return Err("tzif count is negative".to_string());
    }
    let value = value as usize;
    if value > 100_000 {
        return Err("tzif count is too large".to_string());
    }
    Ok(value)
}

fn read_i32(bytes: &[u8], at: usize) -> Result<i32, String> {
    need(bytes, at, 4)?;
    Ok(i32::from_be_bytes([
        bytes[at],
        bytes[at + 1],
        bytes[at + 2],
        bytes[at + 3],
    ]))
}

fn read_i64(bytes: &[u8], at: usize) -> Result<i64, String> {
    need(bytes, at, 8)?;
    Ok(i64::from_be_bytes([
        bytes[at],
        bytes[at + 1],
        bytes[at + 2],
        bytes[at + 3],
        bytes[at + 4],
        bytes[at + 5],
        bytes[at + 6],
        bytes[at + 7],
    ]))
}
