# horbm-actions

Perpetual Open MIT License. © 2026 Galion Labs.

Safe, read-first local OS action handlers for HORBM. Pure Rust stdlib. CPU. Local-first. No shell. No delete.

This crate is a standalone workspace. It is not a member of the repo root `Cargo.toml`. Build it from this directory on the laptop (`G:\galion` / WSL Ubuntu). Cloud agents do not run these tests.

## Safety

Every filesystem action needs a `PermissionManifest`. Roots are canonicalized when the manifest is built.

- `/` is never a root and is never walked.
- Search and notes stay inside allowlisted roots. `/mnt/g/galion-evil` is not under `/mnt/g/galion`.
- Directory symlinks are not followed.
- `.git` and `target` are skipped during search.
- Notes open `{dir}/horbm-notes.txt` in append mode. Existing bytes stay. A symlink at that name is refused.
- Clock, uptime, and memory come from the real host. A missing `/proc` or timezone file is an error. Numbers are never invented.

`PermissionManifest::laptop_wsl()` allowlists `/mnt/g/galion` when that directory exists.

## Handlers

| Call | Reads or writes | Result |
| --- | --- | --- |
| `local_time()` | `/etc/localtime` and the system clock | Local ISO-8601 timestamp and UTC offset |
| `disk_and_uptime(manifest)` | `/proc/uptime`, `/proc/meminfo`, `/proc/mounts` | Uptime seconds, MemTotal / MemAvailable / MemFree, mounts that host an allowlisted root |
| `find_files(manifest, root, query, limit)` | Directory names under `root` | Canonical paths whose filename contains `query` |
| `local_note_append(manifest, dir, text)` | Appends one line to `{dir}/horbm-notes.txt` | Path, written line, whether the file was created |

`disk_and_uptime` reports mount identity from `/proc/mounts`. It does not invent free-disk byte counts.

Bounds: `limit` is 1..=100, a query is at most 128 bytes, a walk visits at most 20_000 entries, a note is at most 4096 bytes and one line.

## Build on the laptop

```bash
cd horbm-core/horbm-actions
cargo test
```

Tests use temporary directories and fixture `/proc` and TZif files. They do not write under `/mnt/g/galion`.

## Licence

MIT. This crate uses the Rust standard library only. No third-party crates.
