// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! HIX1 flat buffer. Sections are 8-byte aligned. Integers are little-endian.
//!
//! A compiler writes this buffer. A query maps it and reads it in place.

use crate::bytes::{align8, put_u16, put_u32, put_u32_at, read_u16, read_u32, str_at};
use crate::IndexError;

/// Magic `HIX1` — HORBM index, version 1.
pub const MAGIC: [u8; 4] = *b"HIX1";
pub const VERSION: u16 = 1;
pub const HEADER_LEN: usize = 96;
pub const DOC_LEN: usize = 32;
pub const PHRASE_LEN: usize = 16;
pub const TERM_LEN: usize = 16;
pub const POSTING_LEN: usize = 12;

pub const FIELD_TITLE: u8 = 1;
pub const FIELD_ALIAS: u8 = 2;

/// BM25 Okapi defaults. Field weights are BM25F-style.
pub const K1: f32 = 1.2;
pub const B_TITLE: f32 = 0.3;
pub const B_ALIAS: f32 = 0.3;
pub const B_BODY: f32 = 0.75;
pub const W_TITLE: f32 = 3.0;
pub const W_ALIAS: f32 = 2.5;
pub const W_BODY: f32 = 1.0;

#[derive(Clone, Copy, Debug)]
pub struct Header {
    pub n_docs: u32,
    pub n_phrases: u32,
    pub n_terms: u32,
    pub n_postings: u32,
    pub avg_title_milli: u32,
    pub avg_alias_milli: u32,
    pub avg_body_milli: u32,
    pub strings_off: u32,
    pub strings_len: u32,
    pub docs_off: u32,
    pub phrases_off: u32,
    pub terms_off: u32,
    pub postings_off: u32,
    pub file_len: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct DocRec {
    pub id_off: u32,
    pub id_len: u16,
    pub title_off: u32,
    pub title_len: u16,
    pub title_toks: u16,
    pub body_off: u32,
    pub body_len: u16,
    pub body_toks: u16,
    pub alias_toks: u16,
}

#[derive(Clone, Copy, Debug)]
pub struct PhraseRec {
    pub off: u32,
    pub len: u16,
    pub field: u8,
    pub doc_id: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct TermRec {
    pub off: u32,
    pub len: u16,
    pub post_start: u32,
    pub post_count: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Posting {
    pub doc_id: u32,
    pub title_tf: u16,
    pub alias_tf: u16,
    pub body_tf: u16,
}

pub fn parse_header(bytes: &[u8]) -> Result<Header, IndexError> {
    if bytes.len() < HEADER_LEN {
        return Err(IndexError::Truncated);
    }
    if bytes[0..4] != MAGIC {
        return Err(IndexError::BadMagic);
    }
    let version = read_u16(bytes, 4)?;
    if version != VERSION {
        return Err(IndexError::UnsupportedVersion(version));
    }
    let header = Header {
        n_docs: read_u32(bytes, 8)?,
        n_phrases: read_u32(bytes, 12)?,
        n_terms: read_u32(bytes, 16)?,
        n_postings: read_u32(bytes, 20)?,
        avg_title_milli: read_u32(bytes, 24)?,
        avg_alias_milli: read_u32(bytes, 28)?,
        avg_body_milli: read_u32(bytes, 32)?,
        strings_off: read_u32(bytes, 36)?,
        strings_len: read_u32(bytes, 40)?,
        docs_off: read_u32(bytes, 44)?,
        phrases_off: read_u32(bytes, 48)?,
        terms_off: read_u32(bytes, 52)?,
        postings_off: read_u32(bytes, 56)?,
        file_len: read_u32(bytes, 60)?,
    };
    if header.file_len as usize != bytes.len() {
        return Err(IndexError::BadLayout);
    }
    check_section(bytes, header.strings_off, header.strings_len)?;
    check_table(bytes, header.docs_off, header.n_docs, DOC_LEN)?;
    check_table(bytes, header.phrases_off, header.n_phrases, PHRASE_LEN)?;
    check_table(bytes, header.terms_off, header.n_terms, TERM_LEN)?;
    check_table(bytes, header.postings_off, header.n_postings, POSTING_LEN)?;
    Ok(header)
}

fn check_section(bytes: &[u8], off: u32, len: u32) -> Result<(), IndexError> {
    let start = off as usize;
    let end = start
        .checked_add(len as usize)
        .ok_or(IndexError::BadLayout)?;
    if start < HEADER_LEN || end > bytes.len() {
        return Err(IndexError::BadLayout);
    }
    Ok(())
}

fn check_table(bytes: &[u8], off: u32, n: u32, rec: usize) -> Result<(), IndexError> {
    let len = (n as usize).checked_mul(rec).ok_or(IndexError::BadLayout)?;
    check_section(bytes, off, len as u32)
}

pub fn read_doc(bytes: &[u8], header: &Header, doc_id: u32) -> Result<DocRec, IndexError> {
    if doc_id >= header.n_docs {
        return Err(IndexError::BadLayout);
    }
    let off = header.docs_off as usize + doc_id as usize * DOC_LEN;
    Ok(DocRec {
        id_off: read_u32(bytes, off)?,
        id_len: read_u16(bytes, off + 4)?,
        title_off: read_u32(bytes, off + 8)?,
        title_len: read_u16(bytes, off + 12)?,
        title_toks: read_u16(bytes, off + 14)?,
        body_off: read_u32(bytes, off + 16)?,
        body_len: read_u16(bytes, off + 20)?,
        body_toks: read_u16(bytes, off + 22)?,
        alias_toks: read_u16(bytes, off + 24)?,
    })
}

pub fn read_phrase(bytes: &[u8], header: &Header, i: u32) -> Result<PhraseRec, IndexError> {
    if i >= header.n_phrases {
        return Err(IndexError::BadLayout);
    }
    let off = header.phrases_off as usize + i as usize * PHRASE_LEN;
    Ok(PhraseRec {
        off: read_u32(bytes, off)?,
        len: read_u16(bytes, off + 4)?,
        field: bytes.get(off + 6).copied().ok_or(IndexError::Truncated)?,
        doc_id: read_u32(bytes, off + 8)?,
    })
}

pub fn read_term(bytes: &[u8], header: &Header, i: u32) -> Result<TermRec, IndexError> {
    if i >= header.n_terms {
        return Err(IndexError::BadLayout);
    }
    let off = header.terms_off as usize + i as usize * TERM_LEN;
    Ok(TermRec {
        off: read_u32(bytes, off)?,
        len: read_u16(bytes, off + 4)?,
        post_start: read_u32(bytes, off + 8)?,
        post_count: read_u32(bytes, off + 12)?,
    })
}

pub fn read_posting(bytes: &[u8], header: &Header, i: u32) -> Result<Posting, IndexError> {
    if i >= header.n_postings {
        return Err(IndexError::BadLayout);
    }
    let off = header.postings_off as usize + i as usize * POSTING_LEN;
    Ok(Posting {
        doc_id: read_u32(bytes, off)?,
        title_tf: read_u16(bytes, off + 4)?,
        alias_tf: read_u16(bytes, off + 6)?,
        body_tf: read_u16(bytes, off + 8)?,
    })
}

pub fn phrase_text<'a>(
    bytes: &'a [u8],
    header: &Header,
    rec: PhraseRec,
) -> Result<&'a str, IndexError> {
    let abs = header
        .strings_off
        .checked_add(rec.off)
        .ok_or(IndexError::BadLayout)?;
    str_at(bytes, abs, rec.len as u32)
}

pub fn term_text<'a>(
    bytes: &'a [u8],
    header: &Header,
    rec: TermRec,
) -> Result<&'a str, IndexError> {
    let abs = header
        .strings_off
        .checked_add(rec.off)
        .ok_or(IndexError::BadLayout)?;
    str_at(bytes, abs, rec.len as u32)
}

pub fn doc_id_str<'a>(
    bytes: &'a [u8],
    header: &Header,
    rec: DocRec,
) -> Result<&'a str, IndexError> {
    let abs = header
        .strings_off
        .checked_add(rec.id_off)
        .ok_or(IndexError::BadLayout)?;
    str_at(bytes, abs, rec.id_len as u32)
}

pub fn doc_title_str<'a>(
    bytes: &'a [u8],
    header: &Header,
    rec: DocRec,
) -> Result<&'a str, IndexError> {
    let abs = header
        .strings_off
        .checked_add(rec.title_off)
        .ok_or(IndexError::BadLayout)?;
    str_at(bytes, abs, rec.title_len as u32)
}

pub fn doc_body_str<'a>(
    bytes: &'a [u8],
    header: &Header,
    rec: DocRec,
) -> Result<&'a str, IndexError> {
    let abs = header
        .strings_off
        .checked_add(rec.body_off)
        .ok_or(IndexError::BadLayout)?;
    str_at(bytes, abs, rec.body_len as u32)
}

pub fn write_header(buf: &mut Vec<u8>, header: &Header) {
    buf.extend_from_slice(&MAGIC);
    put_u16(buf, VERSION);
    put_u16(buf, 0);
    put_u32(buf, header.n_docs);
    put_u32(buf, header.n_phrases);
    put_u32(buf, header.n_terms);
    put_u32(buf, header.n_postings);
    put_u32(buf, header.avg_title_milli);
    put_u32(buf, header.avg_alias_milli);
    put_u32(buf, header.avg_body_milli);
    put_u32(buf, header.strings_off);
    put_u32(buf, header.strings_len);
    put_u32(buf, header.docs_off);
    put_u32(buf, header.phrases_off);
    put_u32(buf, header.terms_off);
    put_u32(buf, header.postings_off);
    put_u32(buf, header.file_len);
    while buf.len() < HEADER_LEN {
        buf.push(0);
    }
}

pub fn patch_file_len(buf: &mut [u8]) {
    let len = buf.len() as u32;
    put_u32_at(buf, 60, len);
}

pub fn pad8(buf: &mut Vec<u8>) {
    while buf.len() % 8 != 0 {
        buf.push(0);
    }
}

pub fn avg_milli(total_toks: u64, n_docs: u32) -> u32 {
    if n_docs == 0 {
        return 1000;
    }
    let milli = total_toks.saturating_mul(1000) / u64::from(n_docs);
    u32::try_from(milli.max(1)).unwrap_or(u32::MAX)
}

pub fn avg_len(milli: u32) -> f32 {
    (milli as f32) / 1000.0
}

pub fn next_aligned(len: usize) -> usize {
    align8(len)
}
