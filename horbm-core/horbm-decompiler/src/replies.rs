// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Reader for the existing `replies.pack` table (`HREP` version 1).
//!
//! The writer lives in `voice-stack/horbm-prefix`. This crate only reads.
//! Layout, little-endian:
//!
//! ```text
//! 0  4  magic HREP
//! 4  4  version u32 = 1
//! 8  4  group_count u32
//! then for each group:
//!   u16 reply_count
//!   for each reply: u32 count, u16 text_len, utf-8 text
//! ```
//!
//! Utterance keys live in `replies.fst` beside the pack. This reader dumps
//! the stored reply text with synthetic ids `reply-{group}-{index}`. The
//! dialogue mix is research-only and must not be committed.

use crate::error::DecompileError;
use crate::record::Record;

pub const REPLIES_MAGIC: &[u8; 4] = b"HREP";
pub const REPLIES_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepliesHeader {
    pub version: u32,
    pub group_count: u32,
    pub reply_count: u32,
}

/// Decode `replies.pack` bytes into inspectable records.
pub fn parse_replies_pack(bytes: &[u8]) -> Result<(RepliesHeader, Vec<Record>), DecompileError> {
    if bytes.len() < 12 {
        return Err(DecompileError::Truncated {
            need: 12,
            have: bytes.len(),
        });
    }
    if &bytes[0..4] != REPLIES_MAGIC {
        return Err(DecompileError::BadMagic {
            got: String::from_utf8_lossy(&bytes[0..4]).into_owned(),
        });
    }
    let version = read_u32(bytes, 4)?;
    if version != REPLIES_VERSION {
        return Err(DecompileError::UnsupportedVersion(
            u16::try_from(version).unwrap_or(u16::MAX),
        ));
    }
    let group_count = read_u32(bytes, 8)?;
    let mut at = 12usize;
    let mut records = Vec::new();
    let mut reply_count = 0u32;
    for group in 0..group_count {
        if at + 2 > bytes.len() {
            return Err(DecompileError::Truncated {
                need: at + 2,
                have: bytes.len(),
            });
        }
        let n = u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
        at += 2;
        for index in 0..n {
            let count = read_u32(bytes, at)?;
            at += 4;
            if at + 2 > bytes.len() {
                return Err(DecompileError::Truncated {
                    need: at + 2,
                    have: bytes.len(),
                });
            }
            let len = u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize;
            at += 2;
            if at + len > bytes.len() {
                return Err(DecompileError::Truncated {
                    need: at + len,
                    have: bytes.len(),
                });
            }
            let text =
                std::str::from_utf8(&bytes[at..at + len]).map_err(|_| DecompileError::BadUtf8 {
                    field: "reply",
                    index: records.len(),
                })?;
            at += len;
            reply_count = reply_count.saturating_add(1);
            let id = format!("reply-{group}-{index}");
            let source = format!("replies.pack group={group} count={count}");
            records.push(Record {
                id,
                text: text.to_string(),
                source,
                tags: vec!["replies".into(), format!("group-{group}")],
                json: None,
            });
        }
    }
    if at != bytes.len() {
        return Err(DecompileError::BadLayout(format!(
            "replies.pack has {} trailing bytes",
            bytes.len() - at
        )));
    }
    Ok((
        RepliesHeader {
            version,
            group_count,
            reply_count,
        },
        records,
    ))
}

/// Build a tiny `HREP` fixture. Tests only. Not a dialogue pack.
#[cfg(test)]
pub fn encode_replies_pack(groups: &[Vec<(u32, String)>]) -> Result<Vec<u8>, DecompileError> {
    let mut out = Vec::new();
    out.extend_from_slice(REPLIES_MAGIC);
    out.extend_from_slice(&REPLIES_VERSION.to_le_bytes());
    let group_count = u32::try_from(groups.len())
        .map_err(|_| DecompileError::BadLayout("too many reply groups".into()))?;
    out.extend_from_slice(&group_count.to_le_bytes());
    for rows in groups {
        let n = u16::try_from(rows.len())
            .map_err(|_| DecompileError::BadLayout("too many replies in one group".into()))?;
        out.extend_from_slice(&n.to_le_bytes());
        for (count, text) in rows {
            out.extend_from_slice(&count.to_le_bytes());
            let bytes = text.as_bytes();
            let len = u16::try_from(bytes.len())
                .map_err(|_| DecompileError::BadLayout("reply text is too long".into()))?;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(bytes);
        }
    }
    Ok(out)
}

fn read_u32(bytes: &[u8], at: usize) -> Result<u32, DecompileError> {
    if at + 4 > bytes.len() {
        return Err(DecompileError::Truncated {
            need: at + 4,
            have: bytes.len(),
        });
    }
    Ok(u32::from_le_bytes([
        bytes[at],
        bytes[at + 1],
        bytes[at + 2],
        bytes[at + 3],
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_pack_round_trip_uses_product_fixture_lines() {
        let groups = vec![
            vec![
                (5, "The kettle is on the hob.".into()),
                (2, "Right here.".into()),
            ],
            vec![(4, "I don't know.".into())],
        ];
        let bytes = encode_replies_pack(&groups).unwrap();
        let (header, records) = parse_replies_pack(&bytes).unwrap();
        assert_eq!(header.group_count, 2);
        assert_eq!(header.reply_count, 3);
        assert_eq!(records[0].id, "reply-0-0");
        assert_eq!(records[0].text, "The kettle is on the hob.");
        assert_eq!(records[2].id, "reply-1-0");
        assert!(records[0].source.contains("count=5"));
    }

    #[test]
    fn truncated_replies_pack_is_rejected() {
        let err = parse_replies_pack(b"HREP\x01\x00\x00\x00").unwrap_err();
        assert!(matches!(err, DecompileError::Truncated { .. }));
    }
}
