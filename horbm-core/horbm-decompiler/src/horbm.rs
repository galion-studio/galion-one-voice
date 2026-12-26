// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! `.horbm` pack v1: `HORBM\x01` header, table offsets, SHA-256 checksum.
//!
//! Layout, little-endian:
//!
//! ```text
//! Header, 96 bytes
//!   0   6   magic          HORBM\x01
//!   6   2   version        u16 = 1
//!   8   4   flags          u32 = 0
//!  12   4   record_count   u32
//!  16   8   records_off    u64
//!  24   8   records_len    u64   record_count * 48
//!  32   8   strings_off    u64
//!  40   8   strings_len    u64
//!  48   8   file_len       u64
//!  56   8   reserved       zeros
//!  64  32   sha256         hash of the file with these 32 bytes zeroed
//!
//! Record table, 48 bytes per record, offsets into the strings blob
//!   0   4   id_off     u32     4  id_len     u32
//!   8   4   text_off   u32    12  text_len   u32
//!  16   4   source_off u32    20  source_len u32
//!  24   4   tags_off   u32    28  tags_len   u32   tags joined by '\n'
//!  32   4   json_off   u32    36  json_len   u32   original JSON, or 0/0
//!  40   8   reserved   zeros
//!
//! Strings blob: concatenated UTF-8. File ends at strings_off + strings_len.
//! ```

use sha2::{Digest, Sha256};

use crate::error::DecompileError;
use crate::record::Record;

/// Magic bytes: `HORBM` plus version mark `\x01`.
pub const MAGIC: &[u8; 6] = b"HORBM\x01";
pub const VERSION: u16 = 1;
pub const HEADER_LEN: usize = 96;
pub const RECORD_LEN: usize = 48;
const CHECKSUM_OFF: usize = 64;
const CHECKSUM_LEN: usize = 32;

/// Header fields after a bounds check. Does not decode records.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HorbmHeader {
    pub version: u16,
    pub flags: u32,
    pub record_count: u32,
    pub records_off: u64,
    pub records_len: u64,
    pub strings_off: u64,
    pub strings_len: u64,
    pub file_len: u64,
    pub checksum: [u8; 32],
}

/// Header plus checksum result, without requiring a full decode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HorbmInspect {
    pub header: HorbmHeader,
    pub checksum_ok: bool,
    pub computed_checksum: [u8; 32],
}

/// Read the header, check magic, version, flags, and table bounds.
pub fn inspect_horbm(bytes: &[u8]) -> Result<HorbmInspect, DecompileError> {
    let header = parse_header(bytes)?;
    check_bounds(bytes, &header)?;
    let computed = checksum_of(bytes);
    let checksum_ok = computed == header.checksum;
    Ok(HorbmInspect {
        header,
        checksum_ok,
        computed_checksum: computed,
    })
}

/// Verify magic, bounds, checksum, UTF-8, unique non-empty ids.
pub fn verify_horbm(bytes: &[u8]) -> Result<HorbmInspect, DecompileError> {
    let inspect = inspect_horbm(bytes)?;
    if !inspect.checksum_ok {
        return Err(DecompileError::ChecksumMismatch {
            stored: hex32(&inspect.header.checksum),
            computed: hex32(&inspect.computed_checksum),
        });
    }
    let _ = decode_records(bytes, &inspect.header)?;
    Ok(inspect)
}

/// Decode every record. Checksum must match.
pub fn parse_horbm(bytes: &[u8]) -> Result<(HorbmHeader, Vec<Record>), DecompileError> {
    let inspect = verify_horbm(bytes)?;
    let records = decode_records(bytes, &inspect.header)?;
    Ok((inspect.header, records))
}

/// Decode records after a bounds check. Used by `inspect` when the checksum
/// does not match, so the header can still be shown.
pub fn decode_horbm_records(bytes: &[u8]) -> Result<Vec<Record>, DecompileError> {
    let inspect = inspect_horbm(bytes)?;
    decode_records(bytes, &inspect.header)
}

/// Write a v1 pack. Used by tests and by a compiler that shares this layout.
pub fn encode_horbm(records: &[Record]) -> Result<Vec<u8>, DecompileError> {
    let mut seen = std::collections::BTreeSet::new();
    for (index, record) in records.iter().enumerate() {
        if record.id.is_empty() {
            return Err(DecompileError::EmptyId { index });
        }
        if !seen.insert(record.id.clone()) {
            return Err(DecompileError::DuplicateId(record.id.clone()));
        }
    }

    let count = u32::try_from(records.len())
        .map_err(|_| DecompileError::BadLayout("record count does not fit u32".into()))?;
    let records_len = (records.len() as u64)
        .checked_mul(RECORD_LEN as u64)
        .ok_or_else(|| DecompileError::BadLayout("record table length overflow".into()))?;
    let records_off = HEADER_LEN as u64;
    let strings_off = records_off
        .checked_add(records_len)
        .ok_or_else(|| DecompileError::BadLayout("strings offset overflow".into()))?;

    let mut strings = Vec::new();
    let mut table = Vec::with_capacity(records.len() * RECORD_LEN);
    for record in records {
        let id = push_str(&mut strings, &record.id)?;
        let text = push_str(&mut strings, &record.text)?;
        let source = push_str(&mut strings, &record.source)?;
        let tags_joined = record.tags.join("\n");
        let tags = push_str(&mut strings, &tags_joined)?;
        let json = match &record.json {
            Some(raw) if !raw.is_empty() => push_str(&mut strings, raw)?,
            _ => (0, 0),
        };
        write_u32(&mut table, id.0);
        write_u32(&mut table, id.1);
        write_u32(&mut table, text.0);
        write_u32(&mut table, text.1);
        write_u32(&mut table, source.0);
        write_u32(&mut table, source.1);
        write_u32(&mut table, tags.0);
        write_u32(&mut table, tags.1);
        write_u32(&mut table, json.0);
        write_u32(&mut table, json.1);
        table.extend_from_slice(&[0u8; 8]);
    }

    let strings_len = strings.len() as u64;
    let file_len = strings_off
        .checked_add(strings_len)
        .ok_or_else(|| DecompileError::BadLayout("file length overflow".into()))?;
    let file_len_usize = usize::try_from(file_len)
        .map_err(|_| DecompileError::BadLayout("file length does not fit usize".into()))?;

    let mut out = vec![0u8; file_len_usize];
    out[0..6].copy_from_slice(MAGIC);
    out[6..8].copy_from_slice(&VERSION.to_le_bytes());
    out[12..16].copy_from_slice(&count.to_le_bytes());
    out[16..24].copy_from_slice(&records_off.to_le_bytes());
    out[24..32].copy_from_slice(&records_len.to_le_bytes());
    out[32..40].copy_from_slice(&strings_off.to_le_bytes());
    out[40..48].copy_from_slice(&strings_len.to_le_bytes());
    out[48..56].copy_from_slice(&file_len.to_le_bytes());
    let rec_start = records_off as usize;
    let rec_end = rec_start + table.len();
    out[rec_start..rec_end].copy_from_slice(&table);
    let str_start = strings_off as usize;
    out[str_start..str_start + strings.len()].copy_from_slice(&strings);
    let sum = checksum_of(&out);
    out[CHECKSUM_OFF..CHECKSUM_OFF + CHECKSUM_LEN].copy_from_slice(&sum);
    Ok(out)
}

pub fn hex32(bytes: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

fn parse_header(bytes: &[u8]) -> Result<HorbmHeader, DecompileError> {
    if bytes.len() < HEADER_LEN {
        return Err(DecompileError::Truncated {
            need: HEADER_LEN,
            have: bytes.len(),
        });
    }
    if &bytes[0..6] != MAGIC {
        return Err(DecompileError::BadMagic {
            got: magic_preview(&bytes[0..bytes.len().min(6)]),
        });
    }
    let version = u16::from_le_bytes(bytes[6..8].try_into().unwrap());
    if version != VERSION {
        return Err(DecompileError::UnsupportedVersion(version));
    }
    let flags = u32::from_le_bytes(bytes[8..12].try_into().unwrap());
    if flags != 0 {
        return Err(DecompileError::BadFlags(flags));
    }
    if bytes[56..64].iter().any(|&b| b != 0) {
        return Err(DecompileError::BadLayout(
            "reserved header bytes are not zero".into(),
        ));
    }
    let mut checksum = [0u8; 32];
    checksum.copy_from_slice(&bytes[CHECKSUM_OFF..CHECKSUM_OFF + CHECKSUM_LEN]);
    Ok(HorbmHeader {
        version,
        flags,
        record_count: u32::from_le_bytes(bytes[12..16].try_into().unwrap()),
        records_off: u64::from_le_bytes(bytes[16..24].try_into().unwrap()),
        records_len: u64::from_le_bytes(bytes[24..32].try_into().unwrap()),
        strings_off: u64::from_le_bytes(bytes[32..40].try_into().unwrap()),
        strings_len: u64::from_le_bytes(bytes[40..48].try_into().unwrap()),
        file_len: u64::from_le_bytes(bytes[48..56].try_into().unwrap()),
        checksum,
    })
}

fn check_bounds(bytes: &[u8], header: &HorbmHeader) -> Result<(), DecompileError> {
    let file_len = usize::try_from(header.file_len)
        .map_err(|_| DecompileError::BadLayout("file_len does not fit usize".into()))?;
    if file_len != bytes.len() {
        return Err(DecompileError::BadLayout(format!(
            "file_len {file_len} does not match byte length {}",
            bytes.len()
        )));
    }
    let expect_records_len = (header.record_count as u64)
        .checked_mul(RECORD_LEN as u64)
        .ok_or_else(|| DecompileError::BadLayout("record table length overflow".into()))?;
    if header.records_len != expect_records_len {
        return Err(DecompileError::BadLayout(format!(
            "records_len {} != record_count {} * {RECORD_LEN}",
            header.records_len, header.record_count
        )));
    }
    if header.records_off != HEADER_LEN as u64 {
        return Err(DecompileError::BadLayout(format!(
            "records_off {} is not {HEADER_LEN}",
            header.records_off
        )));
    }
    let records_end = header
        .records_off
        .checked_add(header.records_len)
        .ok_or_else(|| DecompileError::BadLayout("record table end overflow".into()))?;
    if header.strings_off != records_end {
        return Err(DecompileError::BadLayout(format!(
            "strings_off {} is not records end {records_end}",
            header.strings_off
        )));
    }
    let strings_end = header
        .strings_off
        .checked_add(header.strings_len)
        .ok_or_else(|| DecompileError::BadLayout("strings end overflow".into()))?;
    if strings_end != header.file_len {
        return Err(DecompileError::BadLayout(format!(
            "strings end {strings_end} is not file_len {}",
            header.file_len
        )));
    }
    Ok(())
}

fn decode_records(bytes: &[u8], header: &HorbmHeader) -> Result<Vec<Record>, DecompileError> {
    let strings_off = header.strings_off as usize;
    let strings_len = header.strings_len as usize;
    let strings =
        bytes
            .get(strings_off..strings_off + strings_len)
            .ok_or(DecompileError::Truncated {
                need: strings_off + strings_len,
                have: bytes.len(),
            })?;
    let mut records = Vec::with_capacity(header.record_count as usize);
    let mut seen = std::collections::BTreeSet::new();
    for index in 0..header.record_count as usize {
        let at = HEADER_LEN + index * RECORD_LEN;
        let row = bytes
            .get(at..at + RECORD_LEN)
            .ok_or(DecompileError::Truncated {
                need: at + RECORD_LEN,
                have: bytes.len(),
            })?;
        if row[40..48].iter().any(|&b| b != 0) {
            return Err(DecompileError::BadLayout(format!(
                "record {index} reserved bytes are not zero"
            )));
        }
        let id = slice_str(strings, row, 0, "id", index)?;
        let text = slice_str(strings, row, 8, "text", index)?;
        let source = slice_str(strings, row, 16, "source", index)?;
        let tags_raw = slice_str(strings, row, 24, "tags", index)?;
        let json_len = u32::from_le_bytes(row[36..40].try_into().unwrap());
        let json = if json_len == 0 {
            None
        } else {
            Some(slice_str(strings, row, 32, "json", index)?)
        };
        if id.is_empty() {
            return Err(DecompileError::EmptyId { index });
        }
        if !seen.insert(id.clone()) {
            return Err(DecompileError::DuplicateId(id));
        }
        let tags = if tags_raw.is_empty() {
            Vec::new()
        } else {
            tags_raw.split('\n').map(|s| s.to_string()).collect()
        };
        records.push(Record {
            id,
            text,
            source,
            tags,
            json,
        });
    }
    Ok(records)
}

fn slice_str(
    strings: &[u8],
    row: &[u8],
    field_at: usize,
    field: &'static str,
    index: usize,
) -> Result<String, DecompileError> {
    let off = u32::from_le_bytes(row[field_at..field_at + 4].try_into().unwrap()) as usize;
    let len = u32::from_le_bytes(row[field_at + 4..field_at + 8].try_into().unwrap()) as usize;
    let end = off.checked_add(len).ok_or_else(|| {
        DecompileError::BadLayout(format!("record {index} {field} slice overflow"))
    })?;
    if end > strings.len() {
        return Err(DecompileError::BadLayout(format!(
            "record {index} {field} slice {off}..{end} is outside strings blob {}",
            strings.len()
        )));
    }
    std::str::from_utf8(&strings[off..end])
        .map(|s| s.to_string())
        .map_err(|_| DecompileError::BadUtf8 { field, index })
}

fn push_str(buf: &mut Vec<u8>, text: &str) -> Result<(u32, u32), DecompileError> {
    let off = u32::try_from(buf.len())
        .map_err(|_| DecompileError::BadLayout("strings blob exceeds u32".into()))?;
    let len = u32::try_from(text.len())
        .map_err(|_| DecompileError::BadLayout("string length exceeds u32".into()))?;
    buf.extend_from_slice(text.as_bytes());
    Ok((off, len))
}

fn write_u32(buf: &mut Vec<u8>, n: u32) {
    buf.extend_from_slice(&n.to_le_bytes());
}

fn checksum_of(bytes: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    if bytes.len() >= HEADER_LEN {
        hasher.update(&bytes[..CHECKSUM_OFF]);
        hasher.update([0u8; CHECKSUM_LEN]);
        hasher.update(&bytes[HEADER_LEN..]);
    } else {
        hasher.update(bytes);
    }
    hasher.finalize().into()
}

fn magic_preview(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| {
            if b.is_ascii_graphic() {
                (*b as char).to_string()
            } else {
                format!("\\x{b:02x}")
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_records() -> Vec<Record> {
        vec![
            Record {
                id: "kettle".into(),
                text: "The kettle is on the hob.".into(),
                source: "product-fixture".into(),
                tags: vec!["kitchen".into(), "place".into()],
                json: Some(
                    r#"{"id":"kettle","text":"The kettle is on the hob.","source":"product-fixture","tags":["kitchen","place"]}"#
                        .into(),
                ),
            },
            Record::new("here", "Right here.", "product-fixture", vec!["place".into()]),
        ]
    }

    #[test]
    fn round_trip_keeps_ids_text_source_tags_and_json() {
        let records = fixture_records();
        let bytes = encode_horbm(&records).unwrap();
        assert_eq!(&bytes[0..6], MAGIC);
        let (header, decoded) = parse_horbm(&bytes).unwrap();
        assert_eq!(header.record_count, 2);
        assert_eq!(decoded, records);
        let inspect = inspect_horbm(&bytes).unwrap();
        assert!(inspect.checksum_ok);
    }

    #[test]
    fn bad_magic_is_rejected() {
        let mut bytes = encode_horbm(&fixture_records()).unwrap();
        bytes[0] = b'X';
        let err = parse_horbm(&bytes).unwrap_err();
        assert!(matches!(err, DecompileError::BadMagic { .. }));
    }

    #[test]
    fn truncated_header_is_rejected() {
        let err = inspect_horbm(b"HORBM\x01short").unwrap_err();
        assert!(matches!(err, DecompileError::Truncated { .. }));
    }

    #[test]
    fn checksum_mismatch_is_rejected() {
        let mut bytes = encode_horbm(&fixture_records()).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xff;
        let err = verify_horbm(&bytes).unwrap_err();
        assert!(matches!(err, DecompileError::ChecksumMismatch { .. }));
    }

    #[test]
    fn out_of_bounds_string_slice_is_rejected() {
        let mut bytes = encode_horbm(&fixture_records()).unwrap();
        // id_len of record 0 sits at HEADER_LEN + 4.
        let at = HEADER_LEN + 4;
        bytes[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        // Repair checksum so verify reaches the bounds check.
        bytes[CHECKSUM_OFF..CHECKSUM_OFF + CHECKSUM_LEN].fill(0);
        let sum = checksum_of(&bytes);
        bytes[CHECKSUM_OFF..CHECKSUM_OFF + CHECKSUM_LEN].copy_from_slice(&sum);
        let err = parse_horbm(&bytes).unwrap_err();
        assert!(matches!(err, DecompileError::BadLayout(_)));
    }

    #[test]
    fn empty_pack_is_valid() {
        let bytes = encode_horbm(&[]).unwrap();
        let (_, records) = parse_horbm(&bytes).unwrap();
        assert!(records.is_empty());
        assert_eq!(bytes.len(), HEADER_LEN);
    }
}
