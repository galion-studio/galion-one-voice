// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Zero-allocation CPU query index for HORBM.
//!
//! A turn is a lookup. This crate builds an in-memory inverted index and
//! writes it as a flat `HIX1` buffer that a compiler can emit and a query
//! can read from a byte slice or an mmap. Exact and prefix lookup run on
//! normalised title and alias phrases. Remaining queries score inverted
//! postings with BM25F-style title, alias, and body weights. Stopwords are
//! dropped. Question words `who`, `what`, `how`, `why`, `where`, and `when`
//! stay.
//!
//! [`query`] writes top-K hits and the top-1 versus top-2 margin
//! (`margin = score1 - score2`) so a caller can speak the hit or
//! [`UNKNOWN_REPLY`]. The query path does not allocate after
//! [`QueryScratch::for_index`]. No LLM, no network, no card files.
//!
//! This crate is its own workspace. It is not a member of the root
//! `Cargo.toml` or of `horbm/Cargo.toml`.

#![forbid(unsafe_code)]

mod build;
mod bytes;
mod format;
mod normalize;
mod query;

pub use build::{Doc, IndexBuilder};
pub use format::{
    Header, B_ALIAS, B_BODY, B_TITLE, HEADER_LEN, K1, MAGIC, VERSION, W_ALIAS, W_BODY, W_TITLE,
};
pub use normalize::{is_question_word, is_stopword, normalize_into, NORM_CAP, QUESTION_WORDS};
pub use query::{
    decide, query, Decision, Hit, IndexView, MatchKind, QueryOutcome, QueryScratch, EXACT_SCORE,
    MAX_QUERY_TOKENS, MIN_PREFIX_BYTES, PREFIX_SCORE, UNKNOWN_REPLY,
};

/// Errors from open, build, or query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IndexError {
    Truncated,
    BadMagic,
    UnsupportedVersion(u16),
    BadLayout,
    BadUtf8,
    QueryTooLong,
    EmptyId,
    DuplicateId,
    TooManyDocs,
    ScratchTooSmall,
}

impl core::fmt::Display for IndexError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "horbm-index: {self:?}")
    }
}

impl std::error::Error for IndexError {}

/// Build a buffer from documents. Same as [`IndexBuilder::encode`].
pub fn encode(docs: &[Doc<'_>]) -> Result<Vec<u8>, IndexError> {
    let mut builder = IndexBuilder::new();
    for doc in docs {
        builder.add(*doc)?;
    }
    builder.encode()
}
