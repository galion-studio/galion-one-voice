# S1 — CHIMERA engine + HORBM body driver

Perpetual Open MIT License. (c) 2026 Galion Labs.

This folder is its own Cargo workspace. It is not a member of the repository root workspace. No GitHub Actions file is added here. The numbers in section 4 are one release run of `s1-bench` on the VM that built this branch. They are a hint. The gate is the same binary on the owner's laptop (section 5). Nothing here was listened to.

CHIMERA is used as published. It is not rewritten. Commit `68b4bc7b68c33a458ec784f3f58a76672f1c7a19`. MIT. Jameson Hodge. <https://github.com/jamesondh/chimera-vocal-synth>. <https://www.chimera.audio>.

## 1. Research

### Our frame

`horbm/crates/horbm-breath/src/lib.rs` `Frame` is one 80 ms step: `phase`, relative `volume` (not litres), `flow` (+1 inhale through −1 exhale), relative `pressure` (not cm H₂O), `open_quotient`, `breathiness`, `nasal_coupling`, `mouth_openness`. `FRAME_MS` is 80. `SAMPLE_RATE` is 16 kHz. `INHALE_SAMPLES` is 1280.

`src/glottis.rs` puts Fant open quotient, breathiness, nasal coupling, and mouth openness on that frame. They do not change lung volume. Off speech the open quotient is an abduction (1.0 on inhale, 0.95 on exhale) and breathiness is 1. The rest nasal leak in `nasal_mix` is 0.02. Speech at the rest drive uses Rd 1.0. The crate's own test table, citing Fant and Kruckenberg, expects open quotient 65% at Rd 1.0. `breathiness` at Rd 1.0 is `0.05 + 0.65 * ((rd - 0.5) / 2.2)`.

`crates/galion-source-filter` does not synthesise a word. It filters an existing waveform. `MouthControls::from_breath_frame` reads those four glottal and mouth fields. This driver does not run that filter on CHIMERA's samples. The airway is the filter.

`voice-stack/local-server/src/mouth.rs` is the live mouth (Piper when the feature is on, otherwise a tone or a text mouth). A search of that tree finds no `horbm_breath` call. The 80 ms clock is the speaker clock. This driver is not wired into that server.

`docs/galion-voice-v2/symphony/LUNGS.md`: volume and pressure are relative. Speech is exhaled. A sigh's acoustics are unknown there. `THROAT.md`: open quotient comes from the Liljencrants–Fant timing; unvoiced ticks do not drive the folds. `MOUTH.md`: jaw, tongue, and lips are planning coordinates, not millimetres. `NOSE.md`: `velum_open` is 0..1, not a port area. A hum leaves through the nose with the lips closed.

`docs/research/voice-cpu-2026-11-28/B-articulatory-body.md` on `cursor/articulatory-body-research-646e` (`060e9307`) names CHIMERA as the CPU proof: lungs, folds, branched tract, lips, nose, MIT, headless. It says the Ryzen 7 8745HS figure in CHIMERA's docs is a core-load percent, not an RTF this repo measured. FARGAN stays a vocoder and is not rewritten here.

### CHIMERA

`docs/rust-engine.md` (same commit): `HumanVoice` is `Send`. Steady-state `render(&mut [f32])` allocates nothing. `set_source`, `set_articulation`, and `set_gate` do not allocate. A gestural `schedule` is for a planned score; planners that turn text into gestures allocate and stay off this path. `render` steps in fixed 128-sample sub-blocks. Commands apply at the start of the next `render`.

`HumanVoice::with_defaults(fs)` is the male body at `oversample_for(fs)`. That helper is the smallest integer that keeps the airway above 60 kHz. The comment in `human_voice.rs` says a 16 kHz output at 2× (32 kHz internal) went non-finite. At 16 kHz the factor is 4, so the airway runs at 64 kHz. 80 ms is then 1280 samples, which is 10 sub-blocks of 128.

`VoiceSource::pressure` is lung pressure in cm H₂O. Negative is ingressive. `DEFAULT_SOURCE.pressure` is 7.2. `breathiness` is 0..1. `tension` is 0 lax … 1 pressed. `apply_source` sets `open_quotient = 0.78 - 0.36 * tension + body.open_phase`. `BODY_MALE.open_phase` is 0.

Articulators (`anatomy/human.rs`, `control/articulators.rs`): jaw cm, tongue body `tbX`/`tbY` cm, lip aperture / protrusion / width, velum as port area cm². `NEUTRAL.velum` is −0.15 (a little past closed). The planner's nasal-consonant gesture uses 0.45 cm² (`phonetics/planner.rs`). Calibrated vowels are `vowel_artic(ipa, body)`. `/m/` is `phoneme("m", body)`: lips closed, and the velum is a separate gesture.

There is no lung-volume parameter. Relative volume scales `HumanVoice::output_gain` (1 is the body's default gain). It is not a litre and it does not change cm H₂O. F0 is `VoiceSource::f0`. `f0_hz` of 0 or non-finite keeps the male default, 110 Hz. The bench scenes leave `f0_hz` at 0 and set volume to 0.55, so this run is quieter than the earlier unmapped one.

## 2. Plan

Crate `horbm-poc/s1-chimera`, package `s1-chimera`, git dependency on CHIMERA at the commit above. No vendor copy.

API:

- `BodyFrame` — the breath fields, plus `f0_hz`, plus `pause`, plus `Posture` (`Openness`, `Vowel`, `Hum`). One mouth openness cannot name /i/ versus /ɑ/. The vowel and the hum are CHIMERA's own targets.
- `map_frame(&BodyFrame) -> Mapped` — pure. Tests hit this. No audio.
- `ChimeraMouth::render_frame(&BodyFrame) -> [f32; 1280]` — `set_articulation`, `set_source`, `set_gate`, then one `render`. Tables are parsed in `new`.

Stream: the caller holds one `ChimeraMouth` and passes the next 80 ms frame when it has one. The articulators keep their state, so the jaw and the tongue move across chunks instead of jumping. The gate attacks in about 25 ms and releases in about 70 ms inside CHIMERA. This crate does not add a second ramp.

Map, with the source of each scale:

| Frame field | CHIMERA | Rule |
|---|---|---|
| `pressure` on speech | `VoiceSource.pressure` | `7.2 * relative`, clamped. 7.2 is their vowel default. Not a calibration. |
| `flow` on inhale / exhale | same, sign from the phase | `±7.2 * scale * max(\|flow\|, 0.35)`. Scales 0.50 and 0.55 are knobs. Phase picks the sign. |
| `volume` | `output_gain` | Linear, clamped 0..1. 1 is the gain `HumanVoice::new` set. Not a litre. |
| `f0_hz` | `VoiceSource.f0` | Clamped to 40..800 Hz. 0 or non-finite keeps 110 Hz. |
| `open_quotient` | `tension` | Inverse of their line, male `open_phase` 0, clamped 0..1. |
| `breathiness` | `breathiness` | Clamped 0..1. |
| `nasal_coupling` | velum cm² | Linear from `NEUTRAL.velum` to 0.45. |
| `mouth_openness` | jaw, lip aperture, tongue-body height | On `Openness`, a straight line inside their articulator ranges (knobs). On a vowel, zero at openness 0.5 so the calibrated posture is unchanged, and a knob span away from 0.5. On a hum, not applied. |
| vowel posture | `vowel_artic` | Their male /ɑ i u/. |
| hum | `phoneme("m")` | Their bilabial closure. Velum still follows `nasal_coupling`. |
| `pause`, hold, rest | gate | 0. Inhale, exhale, and speech ask for 1. |

`s1-bench` plays the script below, on one thread, and prints real-time factor. It does not write a WAV.

- `vowel-ɑ`, `vowel-i`, `vowel-u`: speech, openness 0.5, relative pressure 1, eight frames each.
- `nasal-hum`: `/m/` posture, nasal coupling 1, eight frames.
- `breath-in`: inhale, flow +0.8, six frames.
- `sigh-like`: unvoiced exhale, flow from −0.9 to −0.2 over eight frames. Not a measured sigh.
- `laugh-like`: four calls of two speech frames (0.16 s; Table I call duration 0.17 s in Bachorowski, Smoski and Owren 2001, JASA 110(3)) and one rest frame between calls. That gap is not in the table.

## 3. Build

```
horbm-poc/Cargo.toml              workspace, not the repo root
horbm-poc/rust-toolchain.toml     rustc 1.100.1 (edition 2024 dependency)
horbm-poc/s1-chimera/             the crate and s1-bench
```

Release profile: opt-level 3, thin LTO, one codegen unit. That is this crate's profile, not CHIMERA's fat LTO, so a timing here is not their Ryzen percent.

Toolchain file pins 1.100.1 because CHIMERA's `edition = "2024"` does not build on rustc 1.83.

## 4. Test

Mapping: `cargo test --release -p s1-chimera`. The tests check the table above. They do not compare samples to a recording.

Bench method: pin the process to CPU 0 (`sched_setaffinity`, syscall 203 on x86_64). Construct one voice. Render the script once, untimed. Then time two more passes, one `Instant` per 80 ms chunk, nearest-rank p50 and p95 (same rank rule as `horbm_breath::nearest`). Real-time factor is chunk compute time divided by 80 ms. Steady-state allocations are `alloc` calls on a counting global allocator during those timed chunks only. A later pass on a fresh voice prints RMS and peak. That pass is not in the factor. RMS is a level of this run, not a sound-pressure calibration, and not a listening result.

PASS on a machine is: every RMS-pass sample finite, `steady_allocs` 0, mean real-time factor under 1, and p95 chunk under 80 ms.

### VM run (hint, not the gate)

One `cargo run --release -p s1-chimera --bin s1-bench` on this VM, after `cargo test --release -p s1-chimera` (18 passed). Release profile: opt-level 3, thin LTO, codegen-units 1. The model string is what `/proc/cpuinfo` printed. It is not a fuller brand string; the line is `Intel(R) Xeon(R) Processor`. Four processors were online. The bench pinned itself to CPU 0 and spawned no threads. Scene volume is 0.55, and that now scales output gain, so these levels are not the earlier unmapped run.

```
cpu_model: Intel(R) Xeon(R) Processor
cpus_online: 4
rustc: rustc 1.100.1 (20ddd0171 2026-11-25)
chimera_rev: 68b4bc7b68c33a458ec784f3f58a76672f1c7a19
threads: 1
affinity_cpu0: ok
sample_rate_hz: 16000
frame_ms: 80
frame_samples: 1280
oversample: 4
internal_hz: 64000
warmup: three passes over the script, not timed
timed_chunks: 116
passes: 2
min_ms: 7.408885
p50_ms: 7.734616
p95_ms: 7.912575
max_ms: 7.999368
mean_ms: 7.726585
rtf_mean: 0.096582
rtf_p50: 0.096683
rtf_p95: 0.098907
steady_allocs: 0
mapped: volume=output_gain f0=VoiceSource.f0
rms_pass: after the timed loop, a fresh voice, not included in rtf
scene vowel-ɑ frames=8 rms=0.04708030 rms_last4=0.04901959 peak=0.13485754 finite=true
scene vowel-i frames=8 rms=0.04069551 rms_last4=0.03985903 peak=0.13126448 finite=true
scene vowel-u frames=8 rms=0.03328936 rms_last4=0.03272128 peak=0.09677456 finite=true
scene nasal-hum frames=8 rms=0.02771319 rms_last4=0.02719996 peak=0.10371456 finite=true
scene breath-in frames=6 rms=0.00378809 rms_last4=0.00320730 peak=0.02913279 finite=true
scene sigh-like frames=8 rms=0.00374969 rms_last4=0.00196551 peak=0.03588995 finite=true
scene laugh-like frames=12 rms=0.07470647 rms_last4=0.06478891 peak=0.52045345 finite=true
verdict: PASS
```

p95 chunk 7.91 ms is under 80 ms. Mean real-time factor 0.097 is under 1. Steady-state `alloc` count during the 116 timed chunks is 0. The laugh-like peak on this run is 0.52, under CHIMERA's 0.75 output limiter, because volume 0.55 scales the gain.

Verdict on this VM: **PASS**. This is not the laptop gate.

## 5. Laptop gate

Ubuntu WSL. The `horbm-poc` workspace is the current directory. First build needs a network fetch of the pinned CHIMERA commit and of crates.io. No GPU. No API key. The bench binds no socket.

```bash
cd /mnt/g/galion/work/horbm-poc
rustup show
cargo test --release -p s1-chimera
cargo run --release -p s1-chimera --bin s1-bench
```

`rust-toolchain.toml` asks rustup for 1.100.1. `cargo test` is the mapping. `s1-bench` prints `cpu_model`, `p50_ms`, `p95_ms`, `rtf_mean`, `rtf_p50`, `rtf_p95`, `steady_allocs`, per-scene RMS, and `verdict`. Exit 0 is PASS on that CPU. Exit 1 is FAIL. Exit 2 means the binary was not a release build.

Do not treat a GitHub Actions log as this test. This folder does not add one.
