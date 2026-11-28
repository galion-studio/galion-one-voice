# S2 — text to articulation

Agent S2 of the HORBM duplex proof of concept. The body is CHIMERA. This folder turns English text into the gestures CHIMERA already plays, and streams 80 ms of audio plus the live articulator pose. It does not rewrite the synthesizer.

CHIMERA: Jameson Hodge, MIT, <https://www.chimera.audio> and <https://github.com/jamesondh/chimera-vocal-synth>. Pinned crate rev `68b4bc7b68c33a458ec784f3f58a76672f1c7a19`.

## 1. Research

### CHIMERA already speaks

The engine is Rust (`crates/chimera`). The same code runs in the browser and in `chimera render text`. English text goes through a front end, then a gestural planner, then the physical airway. No neural vocoder.

Documented path (<https://github.com/jamesondh/chimera-vocal-synth/blob/main/docs/architecture.md>, <https://github.com/jamesondh/chimera-vocal-synth/blob/main/docs/language-front-ends.md>):

1. `EnglishG2P` (`crates/chimera/src/phonetics/english.rs`). CMUdict when `load_dict` is given the compact `word<TAB>PHONES` file (`public/data/cmudict.txt.gz`). Otherwise letter-to-sound rules. ARPAbet becomes IPA. Function words reduce. Punctuation becomes a phrase break and a pause (0.35 s on `.!?`, 0.18 s on other marks, 0.30 s when the text simply ends).
2. `plan_phrases` (`phonetics/planner.rs`). Each phoneme is a set of gestures on tongue, lips, jaw, velum, larynx: target, stiffness, blend, time. Vowels run under consonants (Öhman coarticulation). `PlanOptions.rate` above 1 shortens durations. `PlanOptions.f0` is the baseline pitch. Intonation is a final fall or a question rise.
3. `HumanVoice::schedule` then `HumanVoice::render`. `chimera render text` uses 48 kHz, male f0 112 Hz, female 205 Hz, child 250 Hz, gestures from t0 = 0.05 s, and 0.30 s of tail (`crates/chimera-cli/src/render.rs`, `say` / `text_f0`).
4. Live pose is `VoiceTelemetry.artic`, 17 channels in `ArticKey` order (`anatomy/human.rs`): jaw, tongue body, tongue tip, root, lips, velum, larynx, epilarynx, ventricular folds, lateral, dorsum.

Their own speech note (<https://github.com/jamesondh/chimera-vocal-synth/blob/main/docs/speech-comparison.md>) says Whisper gets about 37% of the words wrong on this text path, against about 2.7% on the real TSP speakers. The README says the robotic, Vocaloid-like sound stays available as a preset. This is a physical model, not a recorded voice.

### pmvc-tts

<https://huggingface.co/takuma104/pmvc-tts> and <https://github.com/takuma104/physical-modeling-voice-codec> (code MIT, weights CC BY 4.0). A 19 M network writes 21 channels at 100 Hz. CHIMERA plays the track. English phonemes still come from CHIMERA's CMUdict front end. The published files are `en.json` and `en.safetensors` (about 76 MB), not ONNX. The track is tied to CHIMERA commit `e33221d` and to `voices/v1.json`. There is no ONNX graph in that repo to load with `ort` or `tract`.

### Other text-to-gesture code

| Piece | What it is | Why it is not this crate |
| --- | --- | --- |
| STArK, <https://github.com/Lab-MSP/STArK> | Text to SPARC articulation. MIT plus SPARC terms. Named in `docs/galion-voice-v2/symphony/ARTICULATION-LAYER.md`. | A different articulatory code, not CHIMERA's body. |
| VocalTractLab, Pink Trombone | Articulatory synthesizers. GPL-3.0. | Different instrument, and GPL. |
| A new gesture table | Would duplicate `plan_phrases`. | CHIMERA already has one. |

### Prosody hooks already in this repo

- `Brain::apply_prosody` (`horbm/crates/horbm/src/brain.rs`) multiplies `MoodMeta.rate` by the dialogue lean and clamps the product to 0.80..=1.30. It adds `pause_ms` and clamps to 0..=400. It does not touch `pitch_st`. Pitch on the turn comes from the empathy tick (`pitch_shift_st`). Resting mood is rate 1, pitch 0, pause 0 (`MoodMeta::RESTING`).
- `TurnOut.first_clause` / `rest` come from `split_clause` (`horbm/crates/horbm-brain/src/pick.rs`). Unless the line is atomic or already two words or fewer, the first piece is two words and the rest waits.
- `EarlyReply` (`crates/galion-cascade/src/early_reply.rs`) yields a sentence on `.!?` (not `Mr.` or `3.14`) or at 16 words, so TTS can start before the model finishes. That is a coarser cut than `first_clause`.
- `ProsodyExpressor::plan` (`galion-emotion/src/express.rs`) maps a VAD frame to pitch semitones, rate, energy, and a 250 ms pre-pause when arousal is under 0.25. Clamps: pitch ±4 st, rate 0.8..=1.2, energy 0.6..=1.2, pause ≤ 400 ms. `StubExpressor::respond` picks the frame. `tts-piper-stream` `Prosody::ratio` is `2^(st/12)` for a semitone shift.

## 2. Plan

Use CHIMERA's phoneme path. Do not run pmvc-tts.

Why:

- The goal is words out of CHIMERA on one CPU thread, faster than real time, first audio under 200 ms. CHIMERA already does text to gestures to samples in Rust, with no weights and no GPU. The browser worklet is built to run at audio rate.
- pmvc-tts is a second model in front of the same body. Its weights are safetensors, not ONNX, so `ort` / `tract` cannot load them without a conversion we would have to invent. It is also pinned to an older CHIMERA commit. It is not clearly better until someone measures it. That measurement is not this crate.
- STArK and VocalTractLab are different bodies.

What this crate adds, and only this:

- The two-word cut from `split_clause`, so the first 80 ms is rendered before the rest of the string is given to `EnglishG2P`.
- The resting knobs, and the expressor formulas for the named moods. `--rate` and `--pitch-st` replace those numbers. They are not multiplied again the way `apply_prosody` multiplies a lean.
- An 80 ms stream: 3840 samples at 48 kHz, plus the 17 live articulator channels at the end of the chunk. Male 112 Hz, the same as `chimera render text`.
- CMUdict fetched by `scripts/fetch-dict.sh` into `s2-speak/data/` (gitignored). No dictionary means letter-to-sound, and the log says so.

`EarlyReply`'s sentence cut is not the speak cut. The mouth's first piece in this repo is `TurnOut.first_clause` (two words). A sentence boundary would hold the first audio until the period.

Punctuation on the first clause keeps CHIMERA's pause before the rest. A cut in the middle of a sentence does not insert the 0.30 s "text ended" pause, or the words would separate.

Warmth from the expressor is not applied. It is not a measured CHIMERA breathiness.

## 3. What was built

Workspace `horbm-poc/` (not a member of the root workspace). Crate `s2-speak`, binary `s2-say`.

```text
s2-say "text" [--rate N] [--pitch-st N] [--mood NAME] [--body male|female|child]
      [--dict PATH] [--wav PATH] [--pcm PATH]
s2-say --bench [--whole] [--out-dir DIR]
```

Mood names: `neutral` (resting identity), `warm`, `calm`, `sad`, `tired`, `anxious`, `angry`, `joy`, `excited`. Sad and tired share one expressor arm, so they match. Joy and excited use a chosen point inside `EmotionFrame::label`'s region; the point is in `src/mood.rs`, the formula is the expressor's. `neutral` stays rate 1, pitch 0, pause 0 so the bench is the CHIMERA text path.

Stdout is JSON lines (`chunk`, then `done`). `--bench` writes `bench.json` and peak-scaled 16-bit WAVs (scale 0.89 / peak). The `--pcm` file is the engine's float samples, little-endian, unscaled. WAVs are not committed.

Time-to-first-audio is the time from `Speaker::say` until the first 80 ms chunk exists, after the airway and the dictionary are already warm. It includes planning the first clause and rendering that chunk. It does not include the callback's disk write. Real-time factor is (first-clause plan + rest plan + chunk render) / audio duration. Percentiles are the render times of full 80 ms chunks only, nearest index `round((n-1) * p)` on the sorted sample. The short tail chunk is left out of p50/p95.

`--whole` plans the whole line in one CHIMERA call. That is a comparison. The default is the two-word cut.

## 4. Measurements

One run of the final binary on this VM. The laptop run is the one that counts. Nothing here is from GitHub Actions.

Machine, read from the box during that run:

- `rustc 1.100.1 (20ddd0171 2026-11-25)`
- `/proc/cpuinfo` model name: `Intel(R) Xeon(R) Processor`. Family 6, model 207, stepping 2. The file reports `cpu MHz` 2400.000 and bogomips 4800.00. `lscpu` reports KVM, 4 CPUs. The marketing name is not in the file, so it is not stated here.
- `taskset -c 0`. `bench.json` `cpus_allowed` is `0`.
- Release build, thin LTO, `codegen-units = 1`.
- CMUdict loaded: 3330130 bytes of dictionary text. Male body, f0 base 112 Hz, rate 1, pitch 0, mood `neutral`. Airway warm-up `warm_us` 39177 (39.177 ms), not included in time-to-first-audio. Dictionary read time: not measured.
- No non-finite samples.

Gate on the incremental path (the one `s2-say --bench` runs): RTF under 1 and first audio under 200 ms on every sentence. **PASS** on this VM.

| Sentence | First audio (ms) | RTF | Full-chunk p50 (µs) | p95 (µs) | Audio (s) |
| --- | ---: | ---: | ---: | ---: | ---: |
| The kettle is on the stove. | 20.13 | 0.223 | 17139 | 20091 | 2.006 |
| Hello from the physical voice today. | 16.68 | 0.219 | 16934 | 19706 | 2.551 |
| She said the cat sat on the mat. | 16.45 | 0.220 | 17193 | 19612 | 2.366 |
| How are you doing today? | 16.66 | 0.221 | 17044 | 19893 | 1.804 |
| Please speak this short English line. | 16.51 | 0.225 | 17389 | 20411 | 2.606 |

Worst first audio 20.13 ms. Worst RTF 0.225. Planning the first clause was 28–73 µs and the rest 31–59 µs, so the first audio is the 80 ms render. Across 139 full chunks, p50 is 17211 µs and p95 is 20091 µs (min 16287, max 21536). An 80 ms chunk at the pooled p50 takes 17.211 ms of compute, which is 17211/80000 = 0.215 of the audio it covers. Percentile index is `round((n-1) * p)` on the sorted sample.

`--whole` on the same five lines, same process pin, also **PASS**: first audio 15.04–15.47 ms, RTF 0.203–0.209. Warm-up 35783 µs. Pooled full chunks: n = 132, p50 15865 µs, p95 18757 µs.

### Word error rate

Vosk `vosk-model-small-en-us-0.15`, CPU, after ffmpeg resample to 16 kHz mono. Score is Levenshtein edits over reference words, lowercased, punctuation dropped. Not a mean of per-sentence rates.

Incremental path: **11 / 31 = 0.3548**.

| Reference | Vosk heard | Edits |
| --- | --- | ---: |
| The kettle is on the stove. | the kettle his under the stove | 2 |
| Hello from the physical voice today. | federal funds to physical nice today | 4 |
| She said the cat sat on the mat. | she said the cursed said into the merged | 4 |
| How are you doing today? | how are you doing today | 0 |
| Please speak this short English line. | please speak his short english line | 1 |

Whole-line path, same recognizer: **8 / 31 = 0.2581**. "Hello from the physical voice today" was heard as "hello from the physical ice today" (1 edit). "Please speak this short English line" was exact. "The cat sat on the mat" was still wrong ("she said the cursed certain of the merged", 4 edits).

The two-word cut costs some words. "Hello from" survived when the line was planned in one piece and did not survive when it was planned as two pieces. The cat sentence fails either way.

CHIMERA's own note, different sentences and Whisper rather than Vosk, says Whisper is wrong on about 37% of the words of this text path, and about 2.7% on the real speakers: <https://github.com/jamesondh/chimera-vocal-synth/blob/main/docs/speech-comparison.md>. That 37% is their measurement, not this run.

This voice is robotic. It is a physical model, and CHIMERA's README says that robotic, Vocaloid-like sound is part of the instrument. Nobody listened with ears in this run. The recognizer is the evidence: one short question comes through cleanly, and a simple sentence about a cat does not.

The duplex mouth pulls this crate one chunk at a time. `Speaker::duplex` builds the male airway at 16 kHz. `start_at` plans the clause it is given and does not render. `next_chunk` returns one 80 ms buffer (1280 samples). The second pull plans the remainder. `cancel_speech` clears the score. `say` is unchanged: 48 kHz, 50 ms lead, the whole utterance in one call. `DUPLEX_LEAD_S` is 0 so the first duplex chunk contains the start of the word.

## Laptop commands (Ubuntu WSL)

The gate is this directory, not GitHub Actions. No workflow is added.

```bash
cd /mnt/g/galion/work/horbm-poc
rustc --version
bash s2-speak/scripts/fetch-dict.sh
cargo test --release -p s2-speak -- --test-threads=1 --nocapture
cargo build --release -p s2-speak
taskset -c 0 target/release/s2-say --bench --out-dir /tmp/s2-speak-bench
taskset -c 0 target/release/s2-say --bench --whole --out-dir /tmp/s2-speak-whole
bash s2-speak/scripts/fetch-asr.sh
bash s2-speak/scripts/wer.sh /tmp/s2-speak-bench
bash s2-speak/scripts/wer.sh /tmp/s2-speak-whole
```

`rust-toolchain.toml` pins rustc 1.100.1. CHIMERA is edition 2024 and uses let-chains, so 1.88 or newer is required. `taskset -c 0` is the one-thread run. Exit code 0 from `--bench` means every sentence had RTF under 1 and first audio under 200 ms. Exit code 1 is a failed gate. Exit code 2 is a bad argument.

`fetch-dict.sh` reads `CHIMERA_SRC/public/data/cmudict.txt.gz` when that variable is set, otherwise the pinned file on GitHub. `fetch-asr.sh` downloads `vosk-model-small-en-us-0.15` from <https://alphacephei.com/vosk/models> and installs the `vosk` package into `s2-speak/data/venv` when `python3-venv` is present, otherwise into `s2-speak/data/py`. `wer.sh` picks that interpreter. Both downloads stay gitignored.

Needs: curl, unzip, python3, ffmpeg, and a C toolchain for the Rust build. No GPU, no API key.
