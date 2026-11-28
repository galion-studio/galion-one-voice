// SPDX-License-Identifier: MIT
//! Text to articulation for the HORBM duplex proof of concept.
//!
//! CHIMERA speaks the words. This crate only cuts the clause, applies the
//! prosody knobs the brain already has, and streams 80 ms chunks.

mod clause;
mod mood;
mod speak;

pub use clause::split_clause;
pub use mood::{resolve, Prosody};
pub use speak::{
    artic_names, decode_dict, text_f0, ChunkMeta, SayReport, Speaker, Step, When, BENCH_SENTENCES,
    CHUNK_MS, CHUNK_SAMPLES, DUPLEX_LEAD_S, DUPLEX_RATE, SAMPLE_RATE,
};
