// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Compile local JSON knowledge cards and TSV dialogue pairs into one
//! immutable `.horbm` pack.
//!
//! The pack starts with magic `HORBM\x01`, stores a SHA-256 of the payload,
//! and lays out a string table, record table, sorted prefix-key index,
//! inverted token postings, and provenance source offsets for zero-copy
//! reads. Identical input writes identical bytes.
//!
//! This crate does not download data and does not write cards.

mod compile;
mod error;
mod format;
mod ingest;
mod read;
mod token;

pub use compile::{compile_dirs, compile_to_path, encode_records, CompileStats};
pub use error::Error;
pub use format::{
    FLAG_BLOCKED, HEADER_LEN, KIND_CARD, KIND_DIALOGUE, MAGIC, VERSION,
};
pub use ingest::{cards_from_json, load_inputs, pairs_from_tsv, RawRecord};
pub use read::{MappedPack, Pack, RecordView, SourceView};
pub use token::{index_tokens, phrase_key};

/// Laptop knowledge directory. Used only when the caller passes it.
pub const WINDOWS_KNOWLEDGE_DIR: &str = r"G:\galion\horbm\knowledge";

#[cfg(test)]
mod tests {
    use super::*;

    fn kettle_json() -> &'static [u8] {
        br#"{
            "id": "fixture-kettle",
            "title": "The kettle is on the hob.",
            "summary": "The kettle is on the hob.",
            "body": "The kettle is on the hob."
        }"#
    }

    fn gate_json() -> &'static [u8] {
        br#"{
            "id": "fixture-gate",
            "title": "The gate latch sticks.",
            "summary": "The gate latch sticks.",
            "body": "The gate latch sticks on the left."
        }"#
    }

    fn fixture_records() -> Vec<RawRecord> {
        let mut records = cards_from_json("kettle.json", kettle_json()).unwrap();
        records.extend(cards_from_json("gate.json", gate_json()).unwrap());
        records.extend(pairs_from_tsv("pairs.tsv", b"where is the kettle\ton the hob\n").unwrap());
        records
    }

    #[test]
    fn magic_header_is_horbm_v1() {
        let bytes = encode_records(&fixture_records()).unwrap();
        assert_eq!(&bytes[0..6], b"HORBM\x01");
        assert_eq!(u16::from_le_bytes(bytes[6..8].try_into().unwrap()), 1);
        let pack = Pack::parse(&bytes).unwrap();
        assert_eq!(pack.record_count(), 3);
    }

    #[test]
    fn identical_input_writes_identical_bytes() {
        let a = encode_records(&fixture_records()).unwrap();
        let b = encode_records(&fixture_records()).unwrap();
        assert_eq!(a, b);
    }

    #[test]
    fn record_text_and_provenance_round_trip() {
        let bytes = encode_records(&fixture_records()).unwrap();
        let pack = Pack::parse(&bytes).unwrap();
        let kettle = (0..pack.record_count())
            .filter_map(|i| pack.record(i))
            .find(|row| row.id == "fixture-kettle")
            .unwrap();
        assert_eq!(kettle.text, "The kettle is on the hob.");
        assert_eq!(kettle.kind, KIND_CARD);
        assert_eq!(kettle.source.path, "kettle.json");
        assert!(kettle.source.byte_off > 0);
    }

    #[test]
    fn prefix_index_finds_the_normalised_title() {
        let bytes = encode_records(&fixture_records()).unwrap();
        let pack = Pack::parse(&bytes).unwrap();
        let hits = pack.prefix_hits("The kettle");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "fixture-kettle");
    }

    #[test]
    fn token_postings_name_the_kettle_record() {
        let bytes = encode_records(&fixture_records()).unwrap();
        let pack = Pack::parse(&bytes).unwrap();
        let posted = pack.postings("kettle");
        assert!(!posted.is_empty());
        let ids: Vec<&str> = posted
            .iter()
            .filter_map(|idx| pack.record(*idx).map(|row| row.id))
            .collect();
        assert!(ids.contains(&"fixture-kettle"));
    }

    #[test]
    fn flipped_payload_byte_fails_the_checksum() {
        let mut bytes = encode_records(&fixture_records()).unwrap();
        let last = bytes.len() - 1;
        bytes[last] ^= 0xff;
        match Pack::parse(&bytes) {
            Err(Error::Checksum) => {}
            other => panic!("expected checksum error, got {other:?}"),
        }
    }

    #[test]
    fn dialogue_reply_is_the_record_text() {
        let bytes = encode_records(&fixture_records()).unwrap();
        let pack = Pack::parse(&bytes).unwrap();
        let row = (0..pack.record_count())
            .filter_map(|i| pack.record(i))
            .find(|row| row.kind == KIND_DIALOGUE)
            .unwrap();
        assert_eq!(row.extra, "where is the kettle");
        assert_eq!(row.text, "on the hob");
        assert_eq!(row.source.line, 1);
    }
}
