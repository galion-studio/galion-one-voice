# horbm-prefix

Standalone CPU-only English early-guess prefix index for HORBM.

The 7881 duplex server loads a built index from `GALION_PREFIX_INDEX`
when that path exists. The built index and the source dialogues are
research-only; see `RESEARCH-ONLY.md`. They are not in git.

Lookups (lowercase Vosk-style prefix):

1. top-k next words with counts
2. P(end of turn | prefix) from turn-final positions

`build-replies` writes a second table in the same directory: an FST from
a normalised utterance to an id, and `replies.pack` with the top partner
lines. The server loads it from `GALION_CONVO_REPLIES` when that path is
set. Unset leaves replies off.

The map is an [FST](https://github.com/BurntSushi/fst) (`fst` crate,
Andrew Gallant, MIT/Unlicense).

```
export RUSTUP_HOME=/opt/galion/rustup
export PATH=/opt/galion/rustup/toolchains/1.85.0-x86_64-unknown-linux-gnu/bin:$PATH
cargo test
cargo clippy --all-targets -- -D warnings
cargo run --release --bin build-index
cargo run --release --bin build-replies
cargo run --release --bin measure-index
```
