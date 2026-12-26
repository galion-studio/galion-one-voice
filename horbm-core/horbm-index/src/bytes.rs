// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Little-endian reads and writes. No `unsafe`.

use crate::IndexError;

pub fn align8(n: usize) -> usize {
    (n + 7) & !7
}

pub fn put_u16(buf: &mut Vec<u8>, value: u16) {
    buf.extend_from_slice(&value.to_le_bytes());
}

pub fn put_u32(buf: &mut Vec<u8>, value: u32) {
    buf.extend_from_slice(&value.to_le_bytes());
}

pub fn put_u32_at(buf: &mut [u8], off: usize, value: u32) {
    buf[off..off + 4].copy_from_slice(&value.to_le_bytes());
}

pub fn read_u16(bytes: &[u8], off: usize) -> Result<u16, IndexError> {
    let slice = bytes.get(off..off + 2).ok_or(IndexError::Truncated)?;
    Ok(u16::from_le_bytes([slice[0], slice[1]]))
}

pub fn read_u32(bytes: &[u8], off: usize) -> Result<u32, IndexError> {
    let slice = bytes.get(off..off + 4).ok_or(IndexError::Truncated)?;
    Ok(u32::from_le_bytes([slice[0], slice[1], slice[2], slice[3]]))
}

pub fn slice_at(bytes: &[u8], off: u32, len: u32) -> Result<&[u8], IndexError> {
    let start = off as usize;
    let end = start
        .checked_add(len as usize)
        .ok_or(IndexError::BadLayout)?;
    bytes.get(start..end).ok_or(IndexError::Truncated)
}

pub fn str_at(bytes: &[u8], off: u32, len: u32) -> Result<&str, IndexError> {
    let slice = slice_at(bytes, off, len)?;
    core::str::from_utf8(slice).map_err(|_| IndexError::BadUtf8)
}
