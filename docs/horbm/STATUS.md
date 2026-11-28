# HORBM status

Perpetual Open MIT License. (c) 2026 Galion Labs.

Facts from this tree on 2026-11-28. `main` is `579047a34215e7b7af423c598a169e8ae0e3ddf0`. This file does not record a new measurement. A number below is either a constant in the source, a commit, or the owner's live test of binary `f4a3cb25`. Anything else is not measured.

The one laptop command for the optional-all crates is `horbm-poc/scripts/main-gate.sh`. It runs tests only. It does not start a server and it does not bind a port.

## Merged on main

First-parent merges, newest first. The three conversation pulls say "laptop gate not run" in the pull-request body. That gate has not been recorded on these heads.

| Pull | Merge | What landed |
| --- | --- | --- |
| [#415](https://github.com/galion-studio/galion-one-voice/pull/415) build(ear) | `579047a3` | `e095ee97` hears through SpeexDSP and Silero, not an RMS-200 gate. |
| [#414](https://github.com/galion-studio/galion-one-voice/pull/414) build(duplex) | `b80e301b` | `bd3c6c71` yields a finished line at 240 ms and stamps the heard clocks. |
| [#413](https://github.com/galion-studio/galion-one-voice/pull/413) build(brain) | `1937bf3f` | Duplex is the 7881 loop, the shared ear resets per HTTP take, Galion's own lines are spoken, and the reply pack stays silent. |
| [#412](https://github.com/galion-studio/galion-one-voice/pull/412) horbm-poc R3 | `bb0a3e0c` | Matcha, Piper, and CHIMERA mouths plus m2 gestures in one poc loop. The README's laptop `--measure` pass is SHA `6da93975`, not this HEAD. |

Commits inside [#413](https://github.com/galion-studio/galion-one-voice/pull/413), in the order the branch grew them:

| Commit | What the message says |
| --- | --- |
| `f4a3cb25` | Duplex is the default 7881 loop and drafts from the prefix index. This is the binary the laptop was running. |
| `190fba61` | Galion One is served on `/` and the mic goes through the duplex socket. |
| `29259e8c` | Barge-in, smalltalk, and the smoke script stay on the duplex clock. |
| `30bc41e5` | The shared ear resets on each take, and a sentence closes after a normal pause. |
| `dc5fcfe6` | Duplex optional files turn on when they are already on disk. |
| `cef968d9` | Galion's own lines are spoken. The reply pack stays silent. `6791a4d8` had spoken short pack lines; this commit is later and is the tree. |

On this HEAD the spoken path is the comment in `voice-stack/local-server/src/duplex_mode.rs`: an exact phrasebook line, else a confident knowledge card, else exactly `I don't know.` The prefix index supplies P(end of turn) and a next-word completion. The completion is a draft and is not spoken.

`POST /v1/turn` calls `BeginTake` before the samples and `EndTake` after (`duplex_mode.rs` `commit_pcm`). `Duplex::begin_take` clears the recognizer (`horbm-poc/s3-duplex/src/duplex.rs`). `/v1/mic` does not touch the recognizer.

A finished line yields after `FINISHED_PAUSE_MS` (240) of quiet. A filler or an unfinished word holds `FILLER_PAUSE_MS` (640). `snap_sentence_ms` clamps `GALION_EOT_SILENCE_MS` to 160–720 (`horbm-poc/s3-duplex/src/eot.rs`). A card prerender starts once the partial has two words and P(end) is at least 0.5 (`duplex.rs` `prerender_ready`, wired from `HorbmMind::draft_line`).

`horbm-poc/scripts/run-turn-test.sh` binds `127.0.0.1:7882` and refuses 7881. `run-duplex.sh` still defaults to 7881.

## Live on the laptop

Owner's test, 28 Nov 2026, 17:54–18:06 CET, process on 7881, binary `f4a3cb25` (`f4a3cb253d1ed5e880816a4aecf0b0a21b058d77`, 2026-11-28 15:54:40 UTC). That commit is an ancestor of `main`. The running process is missing every later commit on [#413](https://github.com/galion-studio/galion-one-voice/pull/413) (`190fba61` through `cef968d9`, including the ear reset `30bc41e5`), and it is missing [#414](https://github.com/galion-studio/galion-one-voice/pull/414) and [#415](https://github.com/galion-studio/galion-one-voice/pull/415). This agent did not remeasure.

- `POST /v2/say`: "hello" answered the smalltalk-hello card ("Hi there! How can I help?"). "how are you" and "what is a kettle" answered `I don't know.` "thanks" was ok. "what's your name" picked card `world.religion.quran-9-5`.
- WebSocket `/v1/samantha`: "hello" first audio 141 ms. "how are you" was heard as "where you", then a miss, gap 720 ms. "what's your name" first audio 103 ms and the same Quran line. A 3-sentence clip became 3 end-of-turn cuts, all misses. A 10 s ramble became 4, all misses. "hmm" made no turn. Barge-in did not fire.
- `POST /v1/turn` (the Galion One page) kept a shared Vosk ear. Each new take was appended to an earlier ramble, so every HTTP take missed. Ten seconds of speech on the page became one utterance and `I don't know.`

`horbm-poc/README.md` records a separate laptop `--measure` pass at `6da93975` (16:00 CET the same day): response gap p50 80 ms / p95 160 ms, first mouth 80 ms, barge-in stop 160 ms, on the scripted loop. That is not the 7881 mic test above.

## Still open

No open pull request carries these four. The code notes are on `main` or on a branch that was never opened as a pull request.

**Card prerender.** The loop can store a drafted clause (`duplex.rs` `Prerender`, `draft_line` in [#413](https://github.com/galion-studio/galion-one-voice/pull/413), 240 ms yield in [#414](https://github.com/galion-studio/galion-one-voice/pull/414)). The running binary `f4a3cb25` does not have that path. Whether a drafted card is spoken early on the laptop is not measured.

**Vosk ear fix.** The reset is `30bc41e5` inside [#413](https://github.com/galion-studio/galion-one-voice/pull/413). `f4a3cb25` is an ancestor of that commit, not the commit itself, so the running binary does not reset the ear. That matches the sticky ear on `POST /v1/turn`. It has not been laptop-gated on current `main`.

**Spurious end of turn.** The live binary split a 3-sentence clip into 3 turns and a 10 s ramble into 4. Current `main` yields a finished line at 240 ms (`bd3c6c71`, [#414](https://github.com/galion-studio/galion-one-voice/pull/414)). A pause between sentences can still open a turn. Whether that changes the live split is not measured.

**Deploy script.** `scripts/start-galion-one.sh` exists only on branch [`cursor/opt-galion-deploy`](https://github.com/galion-studio/galion-one-voice/tree/cursor/opt-galion-deploy) at `85d443e1` (2026-11-28). There is no pull request. That script binds `127.0.0.1:7882`, refuses 7881, and exports an optional file only when it is already on disk. The branch does not contain [#414](https://github.com/galion-studio/galion-one-voice/pull/414) or [#415](https://github.com/galion-studio/galion-one-voice/pull/415). Its note still says the reply pack is spoken and the sentence pause is 640 ms. On `main`, `cef968d9` keeps the pack silent and `bd3c6c71` yields at 240 ms. `scripts/deploy/release-dryrun.sh` prints a VPS dry-run and refuses `--execute`. It does not install the laptop binary. `run-duplex.sh` still defaults to port 7881.

## Docs that are behind this HEAD

These files were not edited here.

- `docs/horbm/README.md` and `docs/horbm/PLAN-brain.md` still name `main` `86f9f0a7` ([#389](https://github.com/galion-studio/galion-one-voice/pull/389)).
- `horbm-poc/TESTING-DUPLEX.md` still says a pack hit is spoken, and that `GALION_EOT_SILENCE_MS` defaults to 640 and clamps to 480–720. The source on this HEAD does not speak the pack, yields a finished line at 240 ms, and clamps the sentence pause to 160–720.

## Laptop command

From the repo root on WSL. This does not listen, and it does not restart 7881.

```sh
export RUSTUP_HOME=/opt/galion/rustup
export PATH="$RUSTUP_HOME/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH"
export TMPDIR=/mnt/g/galion/work/tmp
cd /mnt/g/galion/work
sh horbm-poc/scripts/main-gate.sh
```

If `horbm-poc/data/fargan/fargan_data.c` or `fargan_data.h` is missing, fetch first (gitignored, not committed):

```sh
sh horbm-poc/m2-expressive/fetch.sh
```

Exit 0 means every crate exited 0 and the FARGAN tables were present. Exit 1 means a compile or a test failed, or rustc 1.100.1 is missing. Exit 2 means the FARGAN tables are missing and every crate that could run exited 0. The table is `$TMPDIR/main-gate.md`. Per-crate logs are `$TMPDIR/main-gate/<crate>.log`.
