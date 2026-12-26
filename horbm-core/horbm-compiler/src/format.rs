// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! `.horbm` pack layout, version 1.
//!
//! All integers are little-endian. Sections after the header are 8-byte
//! aligned so a mapped view can slice UTF-8 and posting tables without
//! copying the file.
//!
//! ```text
//! [0..6)     magic          b"HORBM\x01"
//! [6..8)     version        u16 = 1
//! [8..12)    flags          u32 = 0
//! [12..16)   header_len     u32 = 160
//! [16..20)   record_count   u32
//! [20..24)   string_count   u32
//! [24..28)   prefix_count   u32
//! [28..32)   token_count    u32
//! [32..36)   posting_len    u32   number of u32 record indexes
//! [36..40)   source_count   u32
//! [40..48)   file_len       u64
//! [48..56)   str_tab_off    u64   u32[string_count + 1] blob offsets
//! [56..64)   str_blob_off   u64
//! [64..72)   str_blob_len   u64
//! [72..80)   records_off    u64   record_count * 32
//! [80..88)   prefix_off     u64   prefix_count * 8, sorted by key bytes
//! [88..96)   tokens_off     u64   token_count * 16, sorted by token bytes
//! [96..104)  postings_off   u64   posting_len * 4
//! [104..112) sources_off    u64   source_count * 24
//! [112..144) sha256         digest of bytes [header_len .. file_len)
//! [144..160) reserved       zeros
//! ```
//!
//! Record (32 bytes): `id, key, text, extra, source, kind_flags, 0, 0` as u32.
//! Prefix (8 bytes): `key_str, record_index`.
//! Token (16 bytes): `token_str, posting_start, posting_len, 0`.
//! Source (24 bytes): `path_str, line, byte_off:u64, byte_len, kind`.

/// Magic `HORBM` followed by version byte 1.
pub const MAGIC: [u8; 6] = *b"HORBM\x01";
pub const VERSION: u16 = 1;
pub const HEADER_LEN: usize = 160;
pub const ALIGN: usize = 8;
pub const RECORD_LEN: usize = 32;
pub const PREFIX_LEN: usize = 8;
pub const TOKEN_LEN: usize = 16;
pub const SOURCE_LEN: usize = 24;
pub const CHECKSUM_OFF: usize = 112;

/// Knowledge card.
pub const KIND_CARD: u32 = 1;
/// TSV `(prompt, reply)` pair.
pub const KIND_DIALOGUE: u32 = 2;

/// Card is marked `research_only` or `not_for` contains `answer`.
pub const FLAG_BLOCKED: u32 = 1 << 8;

pub fn align8(n: usize) -> usize {
    (n + (ALIGN - 1)) & !(ALIGN - 1)
}

pub fn put_u16(buf: &mut [u8], off: usize, value: u16) {
    buf[off..off + 2].copy_from_slice(&value.to_le_bytes());
}

pub fn put_u32(buf: &mut [u8], off: usize, value: u32) {
    buf[off..off + 4].copy_from_slice(&value.to_le_bytes());
}

pub fn put_u64(buf: &mut [u8], off: usize, value: u64) {
    buf[off..off + 8].copy_from_slice(&value.to_le_bytes());
}

pub fn get_u16(buf: &[u8], off: usize) -> u16 {
    u16::from_le_bytes(buf[off..off + 2].try_into().unwrap())
}

pub fn get_u32(buf: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(buf[off..off + 4].try_into().unwrap())
}

pub fn get_u64(buf: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(buf[off..off + 8].try_into().unwrap())
}

pub fn kind_of(kind_flags: u32) -> u32 {
    kind_flags & 0xff
}

pub fn flags_of(kind_flags: u32) -> u32 {
    kind_flags & !0xff
}
