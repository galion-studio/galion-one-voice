# horbm-index

Perpetual Open MIT License. (c) 2026 Galion Labs.

Zero-allocation CPU query index for HORBM. A turn is a lookup. This crate
is the lookup: exact and prefix phrases, then BM25F postings, then a
top-1 versus top-2 margin so the caller can speak the hit or
`I don't know.`

It is a standalone crate with its own `Cargo.toml`. It is not a member of
the root workspace. It has no third-party dependencies. It does not read
cards, dialogue, indexes, or weights from git. Those files stay off this
tree.

## What a query does

1. Normalise the ask: lowercase, punctuation to spaces, contractions
   expanded (`what's` → `what is`, `don't` → `do not`).
2. Exact match on a normalised title or alias. One document is a hit.
   Two documents with the same phrase are a tie.
3. Unique prefix match on a title or alias, when the ask is at least
   three bytes and is not already an exact phrase.
4. Otherwise score inverted token postings with BM25F-style weights:
   title `3.0`, alias `2.5`, body `1.0`. Stopwords are dropped.
   Question words `who`, `what`, `how`, `why`, `where`, and `when` stay.

The result carries the top-K hits, each exact score, `margin = score1 - score2`,
and `margin_ratio = score1 / score2`. A unique exact or prefix hit is
unambiguous. A lexical hit is unambiguous when it is alone or its margin
meets the caller's floor. Otherwise the caller speaks `I don't know.`

The 5 ms figure in the HORBM notes is a target for the laptop. This crate
does not publish a measured time. Measure on `G:\galion`.

## Byte buffer

`IndexBuilder::encode` writes `HIX1` version 1: a 96-byte header, a string
table, fixed document records, a sorted phrase table, a sorted term
table, and postings. Integers are little-endian. Sections are 8-byte
aligned. `IndexView::open` reads that buffer in place, including an mmap
from `horbm-compiler`.

## Build and test

Rust 1.85 or newer. Run these on the laptop, from the repo root:

```bash
cargo test --manifest-path horbm-core/horbm-index/Cargo.toml
cargo clippy --manifest-path horbm-core/horbm-index/Cargo.toml --all-targets -- -D warnings
```

Tests use tiny synthetic documents only.

## Pairing

`horbm-compiler` writes the `HIX1` buffer. This crate opens it and
answers. Neither crate commits the buffer.
