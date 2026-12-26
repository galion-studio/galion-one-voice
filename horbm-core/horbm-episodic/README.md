# horbm-episodic

Perpetual Open MIT License. © 2026 Galion Labs.

Local-only episodic user memory for HORBM. One JSONL file. No database daemon. No cloud sync. No telemetry. Consent starts denied.

This crate is standalone. It has its own `Cargo.toml` and is not a member of the repo root workspace or `horbm/Cargo.toml`. It does not replace the existing person diary in `horbm/crates/horbm/src/memory.rs`.

## What it stores

A granted `remember` writes one key and one value. `recall` matches a key or a keyword. `retract` writes a tombstone and compact-rewrites the file so the forgotten key and value are gone. `clear_all` empties the store.

Default consent is `Deny`. A denied store does not create the file, does not write a line, and `recall` returns nothing. The only grant word is `grant` after trim, matching `LOCKS.toml` `[horbm] remember_grant`. `"yes"`, `"true"`, and `"GRANT"` stay deny.

On the Windows laptop the default file is `G:\galion\memory\episodic.jsonl`. On WSL the same disk is `/mnt/g/galion/memory/episodic.jsonl`. Tests use a temp directory or the in-memory buffer. User memory files stay off git.

## Caps

Live records stop at `DEFAULT_CAP` (256). A write past the cap drops the oldest live key, then one O(N) compact rewrite. Compaction walks the live map once, writes a temp file, and replaces the JSONL. Line length and file size are bounded so a corrupt file cannot grow without limit.

## Use

```rust
use horbm_episodic::{Consent, EpisodicStore};

let mut store = EpisodicStore::open_from_flag(
    horbm_episodic::default_store_path(),
    Some("grant"),
);
store.remember("kettle", "on the stove", Consent::Grant);
let hits = store.recall("kettle");
store.retract("kettle");
```

Laptop check, from this directory, on `G:\galion` only:

```bash
cargo test --manifest-path horbm-core/horbm-episodic/Cargo.toml
```

## Credits

- [serde](https://github.com/serde-rs/serde) and [serde_json](https://github.com/serde-rs/json) — MIT OR Apache-2.0, serde-rs.

Galion code in this crate is MIT.
