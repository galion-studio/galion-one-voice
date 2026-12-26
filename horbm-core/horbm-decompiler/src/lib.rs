// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! HORBM pack decompiler and inspector.
//!
//! A `.horbm` file is a transparent table of records: magic `HORBM\x01`,
//! table offsets, UTF-8 strings, and a SHA-256 checksum. This crate reads
//! that file, the existing `replies.pack` (`HREP`) table, and JSONL dumps.
//! It does not compile a pack for production, does not open a network, and
//! does not invent a record that is not in the bytes.
//!
//! [`encode_horbm`] writes the same layout the reader accepts, so a test
//! can build a tiny in-memory fixture. Packs, cards, and dialogue stay off
//! git.

#![forbid(unsafe_code)]

mod dump;
mod error;
mod horbm;
mod jsonl;
mod open;
mod record;
mod replies;

pub use dump::{dump_jsonl, dump_markdown, DumpFormat};
pub use error::DecompileError;
pub use horbm::{
    decode_horbm_records, encode_horbm, inspect_horbm, parse_horbm, verify_horbm, HEADER_LEN,
    MAGIC, RECORD_LEN, VERSION,
};
pub use jsonl::{parse_jsonl, JsonlDoc};
pub use open::{
    detect_kind, inspect_text, open_bytes, open_bytes_inspect, open_path, open_path_inspect,
    verify_text, Pack, PackKind,
};
pub use record::{diff_packs, filter_records, DiffReport, Record};
pub use replies::{parse_replies_pack, REPLIES_MAGIC, REPLIES_VERSION};

/// Crate version string printed by `inspect`.
pub const CRATE_VERSION: &str = env!("CARGO_PKG_VERSION");
