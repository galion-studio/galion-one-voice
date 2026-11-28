# HORBM voice proof of concept

This is a duplex voice loop for G.A.L.I.O.N. It listens and speaks in 80 ms steps, on the CPU only, faster than real time. CHIMERA is the body of the voice: lungs, folds, and a tract. Matcha or Piper can be the clearer mouth. Breaths, laughs, sighs, and "mm-hm" come from the same airway.

The laptop is the gate. GitHub CI is not. Voices, dictionaries, and WAVs stay on the machine and are not committed.

This folder is its own Cargo workspace. It is not a member of the repository root.

## Layout

| Path | What it is |
|---|---|
| `s1-chimera` | CHIMERA body. Maps a breath frame and renders an 80 ms chunk (`s1-bench`). |
| `s2-speak` | Text to speech through CHIMERA's planner and dictionary (`s2-say`). |
| `s3-duplex` | The joined loop (`horbm-duplex-poc`): ear, guess, mouth, barge-in, nods. |
| `m1-mouth` | Piper and Matcha mouths through sherpa-onnx, with rubato to 16 kHz (`m1-say`). |
| `m2-expressive` | Gestures on the CHIMERA body, plus a FARGAN check (`m2-bench`). |
| `CREDITS.md` | Licences in full. |
| `data/` | Fetched voices and tables. Gitignored. |

## Fetch the voices and data

Run these from `horbm-poc/`. They write under `data/` and `s2-speak/data/`, which are gitignored. The Piper and Matcha fetch scripts delete `espeak-ng-data` (GPL) from the archives.

```sh
sh m1-mouth/scripts/fetch-voice.sh
sh m1-mouth/scripts/fetch-matcha.sh
sh m1-mouth/scripts/fetch-asr.sh
sh s2-speak/scripts/fetch-dict.sh
sh m2-expressive/fetch.sh
```

`fetch-voice.sh` gets the Piper LJ Speech voice and the English lexicon. `fetch-matcha.sh` gets the Matcha model and vocoder. `fetch-asr.sh` gets the small Vosk English model used by `wer.sh`. `fetch-dict.sh` gets CMUdict for CHIMERA. `m2-expressive/fetch.sh` gets the FARGAN tables.

## Commands

All of these are run from `horbm-poc/`.

```sh
cargo test --release

cargo run --release -p horbm-duplex-poc -- --measure
cargo run --release -p horbm-duplex-poc -- --measure --mouth piper
cargo run --release -p horbm-duplex-poc -- --measure --mouth chimera
cargo run --release -p horbm-duplex-poc -- --measure --stub-mouth
```

Default `--measure` uses Matcha. `--mouth matcha` is the same. The gate is a scripted two-sided loop. It does not open a socket.

A kettle WAV run (16 kHz mono ear file, scripted partials, optional dictionary):

```sh
cargo run --release -p horbm-duplex-poc -- \
  --wav ear.wav \
  --partials kettle-partials.jsonl \
  --dict s2-speak/data/cmudict.txt.gz \
  --out samantha.wav \
  --log samantha.log.jsonl \
  --mouth matcha
```

Use `--mouth piper` or `--mouth chimera` the same way. Then score the spoken file:

```sh
sh m1-mouth/scripts/wer.sh samantha.wav "The kettle is on the hob."
```

For the earlier sentence benches, `s2-speak/scripts/wer.sh` scores a bench directory or a WAV the same way.

Other useful checks:

```sh
cargo run --release -p s1-chimera --bin s1-bench
cargo run --release -p s2-speak --bin s2-say -- --bench
cargo run --release -p m1-mouth --bin m1-say -- --bench
cargo run --release -p m1-mouth --bin m1-say -- --engine matcha --bench --whole
cargo run --release -p m2-expressive --bin m2-bench
```

## Laptop results

Machine: 13th Gen Intel Core i7-13620H, 16 logical CPUs, rustc 1.100.1 (20ddd0171 2026-11-25), 2026-11-28. Numbers are from the laptop RESULTS files only. The R3 join at `6da93975` is the current gate.

### R3 join (`6da93975`, 16:00 CET) — PASS

`cargo test --release` passed (horbm-duplex-poc 21 lib + 1 integration, m1-mouth 9, m2-expressive 16, s1-chimera 18, s2-speak 8). All four `--measure` mouths exited 0 with `pass=true`. Shared on every mouth: response gap p50 80 ms / p95 160 ms, first mouth 80 ms, barge-in stop 160 ms.

| Mouth | rtf | mouth p50 ms | mouth p95 ms | mouth max ms | pass |
|---|---|---|---|---|---|
| Matcha (default) | 0.0229 | 14.866 | 21.247 | 22.532 | true |
| Piper | 0.0242 | 15.360 | 20.578 | 22.229 | true |
| CHIMERA | 0.0128 | 7.624 | 11.171 | 12.768 | true |
| stub | 0.0002 | 0.020 | 0.030 | 0.805 | true |

`--measure` was pinned to one core (`logical_cpus=1`).

Kettle WAV (scripted partials "where is the kettle", spoken as the first clause "The kettle is", reference "The kettle is on the hob."):

| Mouth | first_audio_ms | WER | edits / words | hypothesis |
|---|---|---|---|---|
| Matcha | 155 | 0.6667 | 4 / 6 | the kettle his mama hub |
| Piper | 254 | 0.8333 | 5 / 6 | the kennel a's my heart |

The clause-chunked kettle speech is hard to understand. Piper's first audio was 254 ms, over the 200 ms bar. That WER is not a `--measure` fail, but it is a real weak point.

### Earlier gates on the same machine

| Gate | SHA | Status | What was measured |
|---|---|---|---|
| S1 CHIMERA body | `4fe2b9dc` | PASS | s1-bench run 1: p50 8.280872 ms, p95 9.609537 ms, rtf_mean 0.106102. Run 2: p50 7.303543 ms, rtf_mean 0.093112. |
| S2 CHIMERA text | `f9ed7aa4` | PASS on timing | Incremental first audio 13.57–19.26 ms, rtf 0.188–0.206. Whole first audio 13.33–14.38 ms, rtf 0.183–0.200. WER 0.3548 (11 / 31) incremental, 0.2581 (8 / 31) whole. |
| S3 duplex (stub mouth) | `6b3bce0d` | PASS | `--measure` rtf 0.0001, gap p50 80 ms / p95 160 ms, barge-in 160 ms, nods 80 ms. |
| R2 integrate (CHIMERA mouth) | `7fefb126` | PASS | s1-bench p50 9.837496 ms, rtf_mean 0.124499. `--measure` rtf 0.0115, mouth p95 9.022 ms, gap 80 / 160, barge-in 160 ms. |
| M1 Piper / Matcha mouth | `c4c4d17c` | FAIL | Piper incremental and whole passed. Matcha incremental passed (WER 0.0968, 3 / 31). Matcha `--whole` failed: s4 first_audio_ms 200.242, just over 200 ms. Matcha whole-sentence WER was 0 / 31. Piper incremental WER 0.1935 (6 / 31), whole WER 0.1613 (5 / 31). |
| M2 gestures | `dce6ea2b` | PASS | CHIMERA-driven Breath / Laugh / Sigh / Mm-hm: chunk p50 about 6.7–6.8 ms, first audio 6.6–7.3 ms, all bars true. FARGAN on stand-in features, not on CHIMERA or Piper audio: chunk p50 1.9088 ms. |

M1 and M2 were folded into R3. Use the R3 trees, not the old M1 or M2 branches.

## Credits and licences

See `CREDITS.md` for the long form. Short version:

- CHIMERA (jamesondh/chimera-vocal-synth) MIT, pinned at `68b4bc7b68c33a458ec784f3f58a76672f1c7a19`. Code only, no weight file.
- sherpa-onnx Apache-2.0.
- Piper `en_US-ljspeech-medium` public domain (LJ Speech, trained from scratch).
- Matcha icefall weights and Vocos Apache-2.0; LJ Speech public domain.
- rubato MIT OR Apache-2.0.
- Vosk `vosk-model-small-en-us-0.15` Apache-2.0.
- FARGAN (Xiph Opus tables) BSD-3-Clause.
- Goldfinch ideas only (tag names and mood-scaled nonverbals). Goldfinch itself is Apache-2.0 and is not linked.

The fetch scripts delete `espeak-ng-data` (GPL) from the Piper and Matcha archives. That tree is not used and must not be committed.
