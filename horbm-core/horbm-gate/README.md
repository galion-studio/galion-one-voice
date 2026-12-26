# horbm-core laptop gate

Perpetual Open MIT License. (c) 2026 Galion Labs.

This folder is the one laptop command that tests every standalone crate under `horbm-core/`. It does not start a server, does not bind a port, and does not touch the live Galion One process on `7881`.

The laptop is the gate. A row is PASS only when that crate's `cargo test` ran and exited 0.

## One-line command

From the repository root on WSL Ubuntu (`G:\galion`, typically `/mnt/g/galion/work` or the clone you keep on `G:`):

```sh
sh horbm-core/horbm-gate/run-horbm-core-gate.sh
```

No `CARGO_HOME` or `TMPDIR` export is required. On this laptop those two paths are often `/opt/galion/cargo` and `/var/cache/galion/tmp`. When either path is missing or not writable, the script falls back to `horbm-core/.gate-tmp/` and deletes that tree on exit, so `git status --short` stays clean.

Each crate gets a 120 second wall-clock timeout, so a hung test is marked `TIMEOUT` and the gate moves on.

## Summary table

The script prints one row per discovered crate:

| Column | Meaning |
| --- | --- |
| crate | Directory name under `horbm-core/` |
| result | `PASS`, `FAIL`, or `TIMEOUT` |
| elapsed_s | Measured wall-clock seconds for that crate's `cargo test` |

Exit 0 means every discovered crate passed. Exit 1 means a crate failed, timed out, ran zero tests, `cargo` was missing, or no crate was found. Zero tests is a fail (`LOCKS.toml` `[gates] zero_tests_is_fail`).

Discovery is `horbm-core/*/Cargo.toml`. `horbm-gate` itself is a shell harness, not a crate, so it is not a row.

## Four-squad architecture

`horbm-core` is sixteen isolated lanes in four squads. Each crate is its own Cargo workspace. Nothing here is a member of the root, `horbm`, or `voice-stack` workspaces. The live 80 ms voice clock, `LOCKS.toml`, and port `7881` stay where they are.

Squad A is the remaining four lanes of this 16-agent build. Their crate directories are not named in this tree yet. The gate picks them up as soon as `horbm-core/<crate>/Cargo.toml` exists.

| Squad | Lane | Path | What it is |
| --- | --- | --- | --- |
| A | A1–A4 | discovered | Four lanes of the same isolated `horbm-core` build. Names land with those crates. |
| B | B1 compiler | `horbm-core/horbm-compiler/` | Compile local JSON cards and TSV pairs into a versioned `.horbm` pack. |
| B | B2 decompiler | `horbm-core/horbm-decompiler/` | Inspect and dump `.horbm` packs, `replies.pack`, and JSONL. |
| B | B3 index | `horbm-core/horbm-index/` | CPU query index: normalise, exact/prefix lookup, BM25F-style scores. |
| B | B4 truth | `horbm-core/horbm-truth/` | Speak a sourced hit, or exactly `I don't know.` |
| C | C1 dialogue | `horbm-core/horbm-dialogue/` | Rank candidate replies against the live turn and recent history. |
| C | C2 composer | `horbm-core/horbm-composer/` | Compose a one- or two-sentence reply from a matched card. |
| C | C3 persona | `horbm-core/horbm-persona/` | Live emotion and persona signals to pacing, brevity, and tone. No canned empathy. |
| C | C4 episodic | `horbm-core/horbm-episodic/` | Local episodic memory. Consent starts denied. |
| D | D1 agent | `horbm-core/horbm-agent/` | One-brain router: conversation, or a local tool call with a risk level. |
| D | D2 protocol | `horbm-core/horbm-protocol/` | Cross-device companion wire. Loopback by default. |
| D | D3 actions | `horbm-core/horbm-actions/` | Safe local device and OS reads. No shell injection. |
| D | D4 gate | `horbm-core/horbm-gate/` | This harness. One command, real exit codes, real timings. |

A miss in the truth lane is `I don't know.` Consent bits stay deny until a session grants them. Knowledge cards stay on the laptop and are not committed.

## What the script does

1. Finds `cargo`. If it is not on `PATH`, it looks under `/opt/galion/rustup` and `$HOME/.cargo/bin`.
2. Checks that `CARGO_HOME` (default `$HOME/.cargo`) and `TMPDIR` (default `/tmp`) are writable. If not, it uses `horbm-core/.gate-tmp/cargo` and `horbm-core/.gate-tmp/tmp`.
3. Sets `CARGO_TARGET_DIR` to `horbm-core/.gate-tmp/target` so crate folders do not collect a `target/` tree from this run.
4. Runs `timeout 120 cargo test --manifest-path horbm-core/<crate>/Cargo.toml` for each crate, in directory order.
5. Restores any `Cargo.lock` the run created or changed, prints the table, removes `.gate-tmp`, and exits.

The script uses POSIX `sh`, `cargo`, and GNU `timeout` from coreutils. Those are the tools already on the WSL laptop. No extra crate is added for the harness.

## Credits

| Piece | Licence | Use |
| --- | --- | --- |
| POSIX shell | IEEE Std 1003.1 | The harness itself. |
| [Cargo](https://github.com/rust-lang/cargo) | MIT OR Apache-2.0 | `cargo test` for each standalone crate. |
| [GNU coreutils `timeout`](https://www.gnu.org/software/coreutils/) | GPL-3.0-or-later | 120 s per-crate wall clock. Invoked as a system tool, not vendored. |
