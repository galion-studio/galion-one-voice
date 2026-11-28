# M1 — clear mouth

Piper (and, behind `--engine matcha`, Matcha) as the HORBM mouth. One frame is 80 ms, 1 280 samples, 16 kHz. The trait matches `s3-duplex`: `speak_chunk` returns `MouthChunk` of `[i16; 1280]`, and `cancel` drops the speech buffer. A backchannel does not.

The float audio is resampled with rubato, then converted to 16-bit at the trait boundary. S3's mouth stores `i16`, so this plug does too.

No GPU, no socket, no paid API. The bench does not listen. Numbers below are from this VM. The laptop run is the one that counts.

## 1. Research

sherpa-onnx 2.0 speaks Piper and Matcha on CPU through ONNX Runtime. The Rust crate is `sherpa-onnx` 2.0.3 (Apache-2.0). It downloads a prebuilt shared library at build time. That library includes ONNX Runtime (MIT).

sherpa-onnx 2.0 removed espeak-ng. `data_dir` is ignored. English goes through a lexicon file, `lexicon-en-us.txt`, from the same tts-models release. piper-phonemize is GPL-3.0-or-later because it embeds espeak-ng. This crate does not link it.

The voice is `en_US-ljspeech-medium`. Its `MODEL_CARD` says the dataset is LJ Speech, public domain, trained from scratch. It is not a Lessac fine-tune. Sample rate on the card is 22 050 Hz. The running model reported 22 050.

Matcha is the icefall LJ Speech export plus the vocos 22 kHz vocoder. The sherpa-onnx maintainer said those weights, including the vocoder, are Apache-2.0 (issue 4265, 21 November 2026). LJ Speech is public domain. The flag is `--engine matcha`. Piper is the default.

rubato 0.16.2 does the rate change. Fixed FFT resampler, one channel, then cut to the integer ratio `samples * 16000 / model_hz` after the resampler's startup delay.

S2's five sentences are unchanged. S2's Vosk word error on its own notes was 11/31 incremental and 8/31 whole. Those numbers are from that branch's NOTES, not from this machine.

## 2. Plan

One workspace at `horbm-poc/m1-mouth`, not a member of the root workspace and not the `horbm-poc` workspace on the other branches.

`speak_chunk` with `index == 0` synthesizes that text, resamples it, and returns the first 1 280 samples. A later call with new text synthesizes that piece and appends it. `cancel` clears the buffer. A backchannel is rendered on the side, scaled to a peak of at most 110, and does not move the speech cursor. If the nod text does not synthesize, a quiet 180 Hz tone is used.

VITS and Matcha each produce a whole piece in one ONNX call. The progress callback fired once, at the end of the piece, on every measured sentence. Later frames are copies out of the buffer.

The bench splits the line after two words, the same cut as `first_clause`, unless `--whole` is set. That two-word cut stays, because those runs were measured. The duplex loop does not use it. Matcha and Piper there call `clause_cut`: the first comma, or the first phrase boundary that leaves 3 to 5 words, otherwise the fifth word. Warm-up is one untimed `Hello.` Model load is also untimed.

## 3. What was built

```text
horbm-poc/m1-mouth/          this workspace
  src/mouth.rs               Mouth trait, Piper and Matcha
  src/resample.rs            rubato to 16 kHz
  src/bin/m1-say.rs          --bench and one line
  scripts/fetch-voice.sh     Piper voice and lexicon
  scripts/fetch-matcha.sh    Matcha and vocos
  scripts/fetch-asr.sh       Vosk small English
  scripts/wer.sh             same score as S2
```

Weights, the lexicon, and Vosk stay in `horbm-poc/data/`, gitignored. `fetch-voice.sh` and `fetch-matcha.sh` delete `espeak-ng-data` from the archives. That directory is GPL-3.0 and is not read.

`m1-say` sets `OMP_NUM_THREADS`, `OPENBLAS_NUM_THREADS`, and `MKL_NUM_THREADS` to 1, and asks sherpa for `num_threads = 1` and `provider = cpu`. The laptop command also pins the process with `taskset -c 0`.

Licenses are in `CREDITS.md`.

## 4. Measurements

One release build, `taskset -c 0`, after a warm `Hello.` Load and warm-up are not in the tables.

Machine, read during the run:

- `rustc 1.100.1 (20ddd0171 2026-11-25)`
- `/proc/cpuinfo` model name: `Intel(R) Xeon(R) Processor`. `vendor_id` `GenuineIntel`. `cpu MHz` `2400.000`. 4 `processor` lines.
- `Cpus_allowed_list` was `0` on every bench.
- Model rate 22 050 Hz, output 16 000 Hz. No non-finite samples.

Percentile index is `round((n-1) * p)` on the sorted full frames. A full frame is 1 280 samples. The short tail is left out of p50 and p95. The max is included so the one slow ONNX call is visible: p95 of a long line is often a buffer copy, because only one or two frames do the synthesis.

Gate for exit 0: every sentence has RTF under 1 and first audio under 200 ms, and the pooled full-frame p95 is under 80 ms. All four runs exited 0. The slowest frame was over 80 ms in every run. That frame is the ONNX call. Copy frames were a few microseconds.

### Piper, two-word cut

Load 1 382 338 µs. Warm-up 94 791 µs. Pooled full frames: n = 140, p50 = 2 µs, p95 = 39 341 µs, max = 105 624 µs. Exit 0.

| Sentence | First audio (µs) | RTF | p50 (µs) | p95 (µs) | max (µs) | Audio (s) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| The kettle is on the stove. | 39341 | 0.058057 | 2 | 39341 | 65761 | 1.811063 |
| Hello from the physical voice today. | 49815 | 0.053178 | 2 | 49815 | 85330 | 2.542500 |
| She said the cat sat on the mat. | 37557 | 0.050778 | 2 | 5 | 105624 | 2.821188 |
| How are you doing today? | 34065 | 0.052555 | 4 | 34065 | 53719 | 1.671750 |
| Please speak this short English line. | 45116 | 0.050352 | 2 | 4 | 87505 | 2.635375 |

Worst first audio 49 815 µs. Worst RTF 0.058057. The callback fired once per piece. On the kettle line the first callback was at 39 151 µs and the first frame returned at 39 341 µs.

Vosk `vosk-model-small-en-us-0.15`: **6 / 31 = 0.1935483870967742**.

| Reference | Vosk heard | Edits |
| --- | --- | ---: |
| The kettle is on the stove. | the cow is the stool | 3 |
| Hello from the physical voice today. | hello from the physical voice today | 0 |
| She said the cat sat on the mat. | she said the cat set one the met | 3 |
| How are you doing today? | how are you doing today | 0 |
| Please speak this short English line. | please speak this short english line | 0 |

### Piper, whole line

Load 1 417 299 µs. Warm-up 97 910 µs. Pooled full frames: n = 126, p50 = 2 µs, p95 = 3 µs, max = 125 074 µs. Exit 0.

| Sentence | First audio (µs) | RTF | p50 (µs) | p95 (µs) | max (µs) | Audio (s) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| The kettle is on the stove. | 102487 | 0.057347 | 2 | 3 | 102487 | 1.787875 |
| Hello from the physical voice today. | 115601 | 0.052156 | 2 | 3 | 115601 | 2.217500 |
| She said the cat sat on the mat. | 125074 | 0.053251 | 2 | 10 | 125074 | 2.350000 |
| How are you doing today? | 72345 | 0.052447 | 2 | 2 | 72345 | 1.380000 |
| Please speak this short English line. | 123973 | 0.049691 | 2 | 3 | 123973 | 2.496125 |

Worst first audio 125 074 µs. Worst RTF 0.057347. On the kettle line the callback fired once, at 102 146 µs, and the first frame returned at 102 487 µs. The model did not hand back an earlier frame.

Vosk: **4 / 31 = 0.12903225806451613**.

| Reference | Vosk heard | Edits |
| --- | --- | ---: |
| The kettle is on the stove. | the kill is on the stove | 1 |
| Hello from the physical voice today. | hello from the physical voice today | 0 |
| She said the cat sat on the mat. | she said the kept search on the met | 3 |
| How are you doing today? | how are you doing today | 0 |
| Please speak this short English line. | please speak this short english line | 0 |

### Matcha, whole line

Same five sentences, `--engine matcha --whole`. Load 1 591 247 µs. Warm-up 115 741 µs. Pooled full frames: n = 136, p50 = 2 µs, p95 = 4 µs, max = 158 009 µs. Exit 0. Sample rate reported by the model: 22 050.

| Sentence | First audio (µs) | RTF | p50 (µs) | p95 (µs) | max (µs) | Audio (s) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| The kettle is on the stove. | 101800 | 0.060674 | 2 | 3 | 101800 | 1.678500 |
| Hello from the physical voice today. | 129066 | 0.053561 | 2 | 3 | 129066 | 2.410813 |
| She said the cat sat on the mat. | 137707 | 0.058742 | 2 | 10 | 137707 | 2.345375 |
| How are you doing today? | 100604 | 0.054527 | 2 | 5 | 100604 | 1.845938 |
| Please speak this short English line. | 158009 | 0.057809 | 2 | 2 | 158009 | 2.734437 |

Worst first audio 158 009 µs. Worst RTF 0.060674. sherpa logged `Skip unknown phonemes` for U+000A on four lines and U+000D on the question. Vosk still heard every word.

Vosk: **0 / 31 = 0**.

| Reference | Vosk heard | Edits |
| --- | --- | ---: |
| The kettle is on the stove. | the kettle is on the stove | 0 |
| Hello from the physical voice today. | hello from the physical voice today | 0 |
| She said the cat sat on the mat. | she said the cat sat on the mat | 0 |
| How are you doing today? | how are you doing today | 0 |
| Please speak this short English line. | please speak this short english line | 0 |

### Matcha, two-word cut

Load 1 653 472 µs. Warm-up 126 305 µs. Pooled full frames: n = 139, p50 = 2 µs, p95 = 45 599 µs, max = 95 170 µs. Exit 0.

| Sentence | First audio (µs) | RTF | p50 (µs) | p95 (µs) | max (µs) | Audio (s) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| The kettle is on the stove. | 45599 | 0.065890 | 2 | 45599 | 72587 | 1.794312 |
| Hello from the physical voice today. | 50912 | 0.052516 | 2 | 3 | 89255 | 2.670250 |
| She said the cat sat on the mat. | 40785 | 0.055295 | 2 | 40785 | 89883 | 2.364125 |
| How are you doing today? | 37659 | 0.054969 | 2 | 37659 | 64405 | 1.857563 |
| Please speak this short English line. | 49888 | 0.056179 | 2 | 3 | 95170 | 2.583188 |

Worst first audio 50 912 µs. Worst RTF 0.065890.

Vosk: **2 / 31 = 0.06451612903225806**. The only miss was the cat line, heard as `she said have a cat sat on the mat` (2 edits). The other four lines were exact.

Nobody listened with ears. The recognizer is the evidence.

## 5. Laptop commands

Ubuntu WSL, from this crate. No GitHub Actions. The first `cargo` build downloads the sherpa-onnx shared CPU library. Nothing binds a port.

```bash
cd /mnt/g/galion/work/horbm-poc/m1-mouth
rustc --version
bash scripts/fetch-voice.sh
bash scripts/fetch-asr.sh
cargo test --release -- --test-threads=1 --nocapture
cargo build --release
taskset -c 0 target/release/m1-say --bench --out-dir /tmp/m1-mouth-bench
taskset -c 0 target/release/m1-say --bench --whole --out-dir /tmp/m1-mouth-whole
bash scripts/wer.sh /tmp/m1-mouth-bench
bash scripts/wer.sh /tmp/m1-mouth-whole
```

Matcha, after the Piper fetch (it reuses the lexicon):

```bash
cd /mnt/g/galion/work/horbm-poc/m1-mouth
bash scripts/fetch-matcha.sh
taskset -c 0 target/release/m1-say --engine matcha --bench --out-dir /tmp/m1-matcha-bench
taskset -c 0 target/release/m1-say --engine matcha --bench --whole --out-dir /tmp/m1-matcha-whole
bash scripts/wer.sh /tmp/m1-matcha-bench
bash scripts/wer.sh /tmp/m1-matcha-whole
```

`rust-toolchain.toml` pins rustc 1.100.1. `taskset -c 0` is the one-core run.

Exit codes:

- `fetch-voice.sh`, `fetch-matcha.sh`, `fetch-asr.sh`: 0 means the files are under `horbm-poc/data/`. A non-zero status means the download failed. Nothing was measured.
- `cargo test --release`: 0 means the unit tests passed. If the voice files are missing, the synthesis test prints `piper voice absent, synthesis not measured` and still passes. That is not a bench.
- `m1-say --bench`: 0 means every sentence had RTF under 1 and first audio under 200 ms, and the pooled full-frame p95 was under 80 ms. 1 means the run finished and a gate missed. 2 means the voice was missing or the arguments were wrong, so nothing was measured.
- `wer.sh`: 0 means it printed the JSON score. 1 means the Vosk model directory was missing (`wer` is null, not measured). 2 means the argument was wrong.

Needs: curl, tar, bzip2, unzip, python3, ffmpeg, and a C toolchain for the Rust build. No GPU, no API key.
