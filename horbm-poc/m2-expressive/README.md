# m2-expressive

Standalone Cargo workspace for the HORBM expressive layer. It is not a member of the root workspace.

Two mouths:

- `nonverbal(kind, mood)` renders a breath, laugh, sigh, or mm-hm and hands it out as 80 ms chunks at 16 kHz (`1280` samples). The duplex backchannel calls this, then `Gesture::next_chunk` once per tick.
- `Fargan` runs the Xiph FARGAN vocoder, one thread, AVX2. One call of `chunk80` is eight 10 ms frames, 80 ms at 16 kHz.

`resample_16_to_24` and `resample_24_to_16` use rubato. FARGAN stays at 16 kHz either way.

## Why this is not Goldfinch

Goldfinch ([flockspeech/flockspeech](https://github.com/flockspeech/flockspeech)) is the research pick for laughs and breaths.

- Code and Goldfinch voice weights: Apache-2.0. Permissive.
- Bundled Vocos weights: MIT. Permissive.
- phonemizer and espeak-ng: GPL-3.0. Restrictive. Their text path installs both.
- Their published figures, not measured here: about 8.7× real time on one M1 thread, first audio about 0.25 s, 24 kHz, about 215–265 MB. 0.25 s is already past a 200 ms first-audio bar, and the engine is a sentence model, not an 80 ms chunk.

This crate does not link Goldfinch. The nonverbal sounds are a small synthesizer (noise, sines, one-pole lowpass) with no weights. They are backchannel gestures, not a neural laugh.

## What FARGAN needs as input

FARGAN does not take PCM. Each 10 ms frame is 20 floats, the first 20 of the LPCNet analysis vector (`dnn/lpcnet_enc.c` in Opus `ba1d664`):

1. `[0..18]` — 18 Bark cepstra. DCT of log10 band energies, then `features[0] -= 4`.
2. `[18]` — PitchDNN pitch code. Period in samples is `floor(0.5 + 256 / 2^(code + 1.5))`, then clamped to 32..=256.
3. `[19]` — voicing. `log(1+exp(5*corr)) / log(1+exp(5)) - 0.5`.

The LPC coefficients that fill floats 20..35 are not read. This crate does not build the LPCNet front-end or PitchDNN, so it cannot turn a waveform into those 20 floats.

CHIMERA is already a 16 kHz waveform. Piper is already vocoded speech, usually at 22050 Hz, which the 16↔24 resampler does not accept. Re-analyzing either and running FARGAN would replace the excitation. That is not a smoother, and it would not keep the speaker. Quality of that path is not measured.

The bench synthesizes a stand-in frame (`stand_in_voiced_frame`): a made-up cepstrum plus a real pitch code and voicing code. The timing is the network. The sound is not a reconstruction of CHIMERA or Piper.

## Fetch, test, bench

From the repo root, on the laptop (WSL Ubuntu). `gcc` and `curl` are required. Nothing listens on a port.

```sh
chmod +x horbm-poc/m2-expressive/fetch.sh
./horbm-poc/m2-expressive/fetch.sh
cargo test --manifest-path horbm-poc/m2-expressive/Cargo.toml
cargo run --release --manifest-path horbm-poc/m2-expressive/Cargo.toml --bin m2-bench
```

Exit codes:

- `fetch.sh`: 0 means the SHA-256 matched and `horbm-poc/data/fargan/fargan_data.c` plus `fargan_data.h` are in place. Non-zero means the download or the checksum failed.
- `cargo test`: 0 means the tests passed.
- `m2-bench`: 0 means it ran and every compared figure is inside the bar (RTF < 1, p95 of the call < 80 ms, first audio < 200 ms). 2 means it ran and at least one of those missed. Any other non-zero means it did not finish.

VM numbers are hints. The gate is this machine: Windows + WSL Ubuntu, i7-13620H, repo at `/mnt/g/galion/work/`.

Response gap and barge-in are not measured here. They belong to the duplex tick.
