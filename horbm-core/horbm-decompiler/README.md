# horbm-decompiler

Perpetual Open MIT License. (c) 2026 Galion Labs.

Standalone CPU crate. Library plus the `horbm-decompile` CLI. It reads a
HORBM binary pack, the existing `replies.pack` table, and JSONL dumps, then
prints the records as JSONL or Markdown with id, source, and tags. HORBM
stays inspectable raw data.

This crate does not compile a production pack, does not open a network, and
does not commit packs, cards, dialogue, or weights.

## Build

Rust 1.85 or newer. From this directory:

```bash
cargo build --release
cargo test
```

The laptop runs those commands. This tree does not record a cloud test run.

## CLI

```bash
cargo run --release -- inspect path/to/pack.horbm
cargo run --release -- verify path/to/pack.horbm
cargo run --release -- dump path/to/pack.horbm --format jsonl
cargo run --release -- dump path/to/pack.horbm --format markdown --limit 20 --filter kettle
cargo run --release -- dump path/to/replies.pack --format jsonl
cargo run --release -- dump path/to/records.jsonl --format markdown
cargo run --release -- diff left.horbm right.horbm
```

| Subcommand | What it prints |
| --- | --- |
| `inspect` | Kind, bytes, version, record count, SHA-256, source count, tag count |
| `verify` | The inspect lines, then `verify=ok`, or an error |
| `dump` | JSONL (default) or Markdown. `--limit` and `--filter` cut the list |
| `diff` | Record ids added, removed, or changed between two packs |

`--filter` is a case-insensitive substring on id, text, source, tags, or stored JSON.

## `.horbm` layout (v1)

Little-endian. Magic is the six bytes `HORBM\x01`.

Header, 96 bytes:

| Offset | Size | Field |
| --- | --- | --- |
| 0 | 6 | magic `HORBM\x01` |
| 6 | 2 | version `u16` = 1 |
| 8 | 4 | flags `u32` = 0 |
| 12 | 4 | record_count `u32` |
| 16 | 8 | records_off `u64` (96) |
| 24 | 8 | records_len `u64` (`record_count * 48`) |
| 32 | 8 | strings_off `u64` |
| 40 | 8 | strings_len `u64` |
| 48 | 8 | file_len `u64` |
| 56 | 8 | reserved zeros |
| 64 | 32 | SHA-256 of the file with these 32 bytes zeroed |

Each record is 48 bytes. Offsets are into the strings blob:

| Offset | Field |
| --- | --- |
| 0 | id_off, id_len (`u32`, `u32`) |
| 8 | text_off, text_len |
| 16 | source_off, source_len |
| 24 | tags_off, tags_len (tags joined by newline) |
| 32 | json_off, json_len (original JSON object, or 0/0) |
| 40 | reserved zeros |

The strings blob is concatenated UTF-8. The file ends at `strings_off + strings_len`.
`verify` checks magic, version, flags, bounds, checksum, UTF-8, and unique non-empty ids.

`encode_horbm` in the library writes this layout so tests can build a tiny
in-memory fixture. A compiler that writes `.horbm` files should use the same
bytes.

## Other inputs

`replies.pack` is the `HREP` version 1 table written by
`voice-stack/horbm-prefix`. Utterance keys stay in `replies.fst`. This
reader dumps stored reply text with ids `reply-{group}-{index}` and source
`replies.pack group=N count=C`. That dialogue mix is research-only. Do not
commit the pack.

JSONL is one object per line. A single object or a JSON array of objects
also loads. Id comes from `id`, `record_id`, `card_id`, or `item_id`. Text
comes from `text`, `body`, `clause`, or `reply`. Source comes from `source`,
`provenance`, or `sources[].title`. Tags come from `tags`.

## Credits

- [`serde_json`](https://github.com/serde-rs/json) — MIT OR Apache-2.0
- [`sha2`](https://github.com/RustCrypto/hashes) from RustCrypto — MIT OR Apache-2.0

## Data rule

Never commit `.horbm` packs, `replies.pack`, cards, dialogue JSONL, or weights.
Unit tests build tiny product-fixture bytes in memory (`The kettle is on the hob.`,
`Right here.`). They do not load a corpus.
