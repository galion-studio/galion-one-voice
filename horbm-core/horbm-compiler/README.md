# horbm-compiler

Perpetual Open MIT License. (c) 2026 Galion Labs.

Standalone crate. Own `Cargo.toml`. It is not a member of the root, `horbm`, or `voice-stack` workspaces.

`horbm-compile` reads local directories of JSON knowledge cards and/or TSV `(prompt, reply)` pairs and writes one immutable `.horbm` pack. The pack is laid out for zero-copy `mmap` reads on the CPU. Identical input writes identical bytes. The CLI prints the record count, byte size, and elapsed milliseconds from that run.

Cards, dialogue files, and `.horbm` packs stay on the machine that compiled them. Do not commit them.

## Laptop test

Rust 1.85. From the repository root on the laptop (`G:\galion`):

```text
cargo test --manifest-path horbm-core/horbm-compiler/Cargo.toml
```

The tests use tiny in-memory fixtures only. They do not read `G:` and they do not write a pack into git.

## Compile

```text
cargo run --manifest-path horbm-core/horbm-compiler/Cargo.toml --release --bin horbm-compile -- --cards G:\galion\horbm\knowledge --out G:\galion\horbm\packs\knowledge.horbm
```

Dialogue pairs, when a local TSV directory is already on disk:

```text
cargo run --manifest-path horbm-core/horbm-compiler/Cargo.toml --release --bin horbm-compile -- --cards G:\galion\horbm\knowledge --tsv DIR --out G:\galion\horbm\packs\knowledge.horbm
```

When `--cards` is omitted, `GALION_HORBM_KNOWLEDGE` is used if that value is a directory. On Windows, `G:\galion\horbm\knowledge` is used when that directory already exists. Nothing is created except the output file and its parent directories.

A successful run prints one line:

```text
horbm-compile: records=<n> cards=<n> dialogues=<n> bytes=<n> elapsed_ms=<n> out=<path>
```

Those numbers are measured by the process that ran. This page publishes none.

## Pack format, version 1

Magic is `HORBM\x01`. Integers are little-endian. The 160-byte header holds counts, section offsets, and a SHA-256 of every byte after the header.

| Section | Contents |
| --- | --- |
| String table | `u32` offsets plus a UTF-8 blob. Record fields are string ids. |
| Record table | 32-byte rows: id, prefix key, text, extra, source index, kind and flags. |
| Prefix-key index | Sorted `(key, record)` pairs. Binary search, then a prefix walk. |
| Token postings | Sorted token directory and packed `u32` record indexes. |
| Provenance | Source path, TSV line (0 for JSON), byte offset, byte length, kind. |

Kind `1` is a knowledge card. Kind `2` is a dialogue pair. Flag bit 8 marks a card with `research_only` or `not_for` containing `answer`.

JSON input may be one card object, an array of cards, or an object with a `cards` array. A JSON object with no `id` is skipped. TSV is two tab-separated columns. A first line `prompt` / `reply` is a header.

Open a pack with `MappedPack::open`. Lookups return `&str` slices into the mapping.

## Credits

| Piece | Licence | Use |
| --- | --- | --- |
| [`serde_json`](https://github.com/serde-rs/json) | MIT OR Apache-2.0 | Parse JSON knowledge cards. |
| [`sha2`](https://github.com/RustCrypto/hashes) | MIT OR Apache-2.0 | SHA-256 integrity checksum. |
| [`memmap2`](https://github.com/RazrFalcon/memmap2-rs) | MIT OR Apache-2.0 | Read-only `mmap` of a finished pack. |

SHA-256 follows FIPS 180-4, as implemented by the `sha2` crate.
