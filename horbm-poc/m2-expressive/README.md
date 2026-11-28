# m2-expressive

Standalone Cargo workspace for the HORBM expressive layer. It is not a member of the root workspace.

Two mouths:

- `nonverbal(kind, mood)` builds a short gesture score and plays it through `s1-chimera`'s `ChimeraMouth`. Each `Gesture::next_chunk` is one 80 ms frame, `[f32; 1280]` at 16 kHz, the same clock as speech.
- `Fargan` runs the Xiph FARGAN vocoder, one thread, AVX2. One call of `chunk80` is eight 10 ms frames, 80 ms at 16 kHz.

`resample_16_to_24` and `resample_24_to_16` use rubato. FARGAN stays at 16 kHz either way.

## Why this is not Goldfinch

Goldfinch ([flockspeech/flockspeech](https://github.com/flockspeech/flockspeech)) is the research pick for laughs and breaths.

- Code and Goldfinch voice weights: Apache-2.0. Permissive.
- Bundled Vocos weights: MIT. Permissive.
- phonemizer and espeak-ng: GPL-3.0. Restrictive. Their text path installs both.
- Their published figures, not measured here: about 8.7× real time on one M1 thread, first audio about 0.25 s, 24 kHz, about 215–265 MB. 0.25 s is already past a 200 ms first-audio bar, and the engine is a sentence model, not an 80 ms chunk.

This crate does not link Goldfinch and does not copy its code. The tag names (`[breath]`, `[laugh]`, `[sigh]`, and a nasal mm-hm) and the idea that mood scales the gesture are taken from it. Each tick of the score sets lung pressure, glottal adduction, an F0 contour, aspiration, and the tract: lips, jaw, velum.

`s1-chimera` (`BodyFrame`, `ChimeraMouth`) is the workspace crate, which pins CHIMERA `68b4bc7b` (MIT, Jameson Hodge). That crate is not edited. Each score frame's `f0_hz` is written to `BodyFrame.f0_hz`, and `map_frame` puts it on `VoiceSource.f0` the same way speech does. Zero, which a breath uses, keeps the male default of 110 Hz. A sigh's later speech frames are lower than its first. An mm-hm's second frame is higher than its first. Pressure, adduction (open quotient), aspiration (breathiness), and the articulators are mapped as before.

`Mood.energy` (0..1) and `Mood.valence` (-1..1) scale those scores. The old noise/sine generator is `--no-default-features --features fallback-osc`.

## What FARGAN needs as input

FARGAN does not take PCM. Each 10 ms frame is 20 floats, the first 20 of the LPCNet analysis vector (`dnn/lpcnet_enc.c` in Opus `ba1d664`):

1. `[0..18]` — 18 Bark cepstra. DCT of log10 band energies, then `features[0] -= 4`.
2. `[18]` — PitchDNN pitch code. Period in samples is `floor(0.5 + 256 / 2^(code + 1.5))`, then clamped to 32..=256.
3. `[19]` — voicing. `log(1+exp(5*corr)) / log(1+exp(5)) - 0.5`.

The LPC coefficients that fill floats 20..35 are not read. This crate does not build the LPCNet front-end or PitchDNN, so it cannot turn a waveform into those 20 floats.

CHIMERA is already a 16 kHz waveform. Piper is already vocoded speech, usually at 22050 Hz, which the 16↔24 resampler does not accept. Re-analyzing either and running FARGAN would replace the excitation. That is not a smoother, and it would not keep the speaker. Quality of that path is not measured.

The bench synthesizes a stand-in frame (`stand_in_voiced_frame`): a made-up cepstrum plus a real pitch code and voicing code. The timing is the network. The sound is not a reconstruction of CHIMERA or Piper.

## Fetch, test, bench

Run this on the laptop (WSL Ubuntu, repo at `/mnt/g/galion/work/`). `gcc`, `curl`, and rustup are required. `rust-toolchain.toml` selects rustc 1.100.1 because CHIMERA is edition 2024. Nothing listens on a port. The bench writes `/tmp/m2-breath.wav`, `/tmp/m2-laugh.wav`, `/tmp/m2-sigh.wav`, and `/tmp/m2-mm-hm.wav` after the cold render, outside the timed loop.

This crate is a member of the `horbm-poc` workspace. The bench below is unchanged.

```sh
cd /mnt/g/galion/work
chmod +x horbm-poc/m2-expressive/fetch.sh
./horbm-poc/m2-expressive/fetch.sh
cargo test --manifest-path horbm-poc/m2-expressive/Cargo.toml
cargo test --manifest-path horbm-poc/m2-expressive/Cargo.toml --no-default-features --features fallback-osc
cargo run --release --manifest-path horbm-poc/m2-expressive/Cargo.toml --bin m2-bench
```

Exit codes:

- `fetch.sh`: 0 means the SHA-256 matched and `horbm-poc/data/fargan/fargan_data.c` plus `fargan_data.h` are in place. Non-zero means the download or the checksum failed.
- `cargo test`: 0 means the tests passed.
- `m2-bench`: 0 means it ran and every compared figure is inside the bar (RTF < 1, p95 of an 80 ms chunk < 80 ms, first audio < 200 ms). First audio is `nonverbal` plus the first `next_chunk`. RTF is the p50 chunk time divided by 80 ms. Exit 2 means it ran and at least one of those missed. Any other non-zero means it did not finish.

The gate is this machine: Windows + WSL Ubuntu, i7-13620H. Response gap and barge-in belong to the duplex tick. The bench prints `gap_p50_ms: not measured` and `barge_in_ms: not measured`.
