# B — articulatory body on CPU

Perpetual Open MIT License. (c) 2026 Galion Labs.

Research only. No product code. No pull request. No license file in this repo was edited. Written 2026-11-28, license pass the same day.

Stars and `pushed_at` dates are the GitHub repository API on that day. A date is a last push, not a promise that the tip builds. CPU speed is quoted only where a source states a number. Otherwise it is **not measured**. "Sounds human" is written only where a listening result was opened. A demo you can click is not that result.

Any license is fine for this research and for a private laptop proof. **Permissive** here means MIT, Apache-2.0, or BSD (including a BSD-style text that was opened). **Restrictive** means GPL, LGPL, EUPL, or another copyleft. CC-BY is attribution, not one of those three. CC0 is public domain. "Not stated" means the page that was opened did not name a license. None of these marks is a product decision.

## Recommendations

### 1. Private CPU proof: CHIMERA, native Rust CLI

**Why.** [jamesondh/chimera-vocal-synth](https://github.com/jamesondh/chimera-vocal-synth) is Rust, 3426 stars, last push 2026-11-28, code license MIT (permissive). The README says every sound is a simulated airway: lungs, vocal folds, a branched tract, lips, and a nose, and that the tongue, lips, and jaw can be dragged. There is no neural weight. The same engine has a headless `chimera` CLI. [docs/rust-engine.md](https://github.com/jamesondh/chimera-vocal-synth/blob/main/docs/rust-engine.md) says steady-state `render` allocates nothing, and on a Ryzen 7 8745HS the male voice at 2× oversampling used 19–21% of one core native (offline) and 32% as wasm in Chromium. That page does not publish an RTF ratio, so none is stated here. The README calls the engine real-time-safe. That is the author's contract, not a measurement on our machine.

**Code.** MIT, permissive. **Weights.** None. **Data.** CMUdict file is a BSD-style redistribution text (permissive). The README says the body-rig mesh is CC0. Fonts were not opened.

**Other options.** [sunsided/synthie-trombone](https://github.com/sunsided/synthie-trombone) is also Rust and names a velum, but the code is EUPL-1.2 (restrictive) and the speed claim is "the release build keeps up with the sound card," with no number. [lostmsu/pink-trombone](https://github.com/lostmsu/pink-trombone) is MIT Rust and last moved on 2021-08-02; the README that was opened does not name a velum, and synthie's README says that port allocates. [TUD-STKS/VocalTractLabBackend-dev](https://github.com/TUD-STKS/VocalTractLabBackend-dev) documents more anatomy (subglottal system, geometric glottis, 19 tract controls) but is GPL-3.0, and the only speed number opened is real-time factor 2 in 2018, which is slower than real time ([Marwitz, Stone, Birkholz](https://www.vocaltractlab.de/publications/marwitz-2018-essv.pdf)). Praat's articulatory page says a 0.5 s utterance took about 1 second on a 2019 computer ([manual](https://www.fon.hum.uva.nl/praat/manual/Articulatory_synthesis.html)). TubeTalker's 2011 note says about 8:1 ([PDF](https://bpb-us-e2.wpmucdn.com/sites.arizona.edu/dist/f/80/files/2023/10/Story-2011_0-1.pdf)) and no current source tree was found.

**First test, out of tree, no wav committed.** `cargo run --release -p chimera-cli -- render vowels` (the README's command). Time one second of audio on this CPU. Pass only if the wall clock is under one second. Then try to set lungs, folds, tongue, lips, jaw, and nose from one `horbm_breath::Frame`. If a control has no pin, write "not mapped." Do not run `galion-source-filter` on the same samples.

### 2. Do not rewrite FARGAN. Feed it.

**Why.** FARGAN already takes 18 Bark cepstra, a pitch period, and a voicing bit at 10 ms ([paper](https://arxiv.org/html/2405.21069)). The Xiph demo text says 600 MFLOPS and less than 1% of one laptop core ([Opus 1.5 demo](https://gitlab.xiph.org/xiph/opus-website/-/blob/b34047420fc435937925b04ea9fa58456d5f8aec/demo/opus-1.5/index.html)). If the CHIMERA vowel sounds thin, analyse that waveform into those three streams and run the existing `fargan_demo`. Do not train it and do not fork it.

**Code.** [xiph/opus](https://github.com/xiph/opus) `COPYING` is a 3-clause BSD text (permissive). The GitHub license field is `NOASSERTION`. **Weights.** The FARGAN tables live in that same tree. A separate weights license was not found, so the code text is the one that was read. [xiph/LPCNet](https://github.com/xiph/LPCNet) is BSD-3-Clause (permissive) and its README tells readers to switch to FARGAN. Its own figure is about 3 GFLOP. hn-NSF and DDSP were considered and left as feature vocoders: absolute CPU real-time factor not measured in the pages opened.

### 3. Anatomy check, still private: VocalTractLab offline

**Why.** It is the only opened model whose manual names a subglottal system, a geometric glottis, an LF source, a velum, a tongue, lips, a jaw path, a nasal cavity, and sinuses ([VTL 2.4 manual](https://vocaltractlab.de/download-vocaltractlab/VTL2.4-manual.pdf)). Use it offline to see whether CHIMERA's controls are enough, not on the 80 ms tick. The 2018 real-time factor of 2 fails the live clock.

**Code.** GPL-3.0, restrictive. Fine for a private laptop. Not a product choice. **Weights.** None. **Data.** Speaker files ship in the GPL download. A separate data license was not found.

**Other options.** Praat Artword (GPL-3.0 or later, restrictive; lungs, interarytenoid, levator palatini, masseter, orbicularis oris named in the tutorial). Gnuspeech tube radii plus a velar opening (GPL ports restrictive; [emer/gospeech](https://github.com/emer/gospeech) is BSD-3-Clause, permissive, 3 stars). Maeda syllable code [FBerthommier/Syllable_Synthesis](https://github.com/FBerthommier/Syllable_Synthesis) is MIT, permissive, and its parameter list was not opened. [TTWNO/klatt](https://github.com/TTWNO/klatt) is Apache-2.0, permissive, Rust, `no_std`, and it is a formant filter, not a tongue. Speed not measured. It is the fallback if both physical engines fail the ear, because its frame can become FARGAN's cepstra.

### 4. Optional text driver, not the radiator: pmvc-tts on CHIMERA

**Why.** [takuma104/pmvc-tts](https://huggingface.co/takuma104/pmvc-tts) writes 21 channels at 100 Hz for tongue, jaw, lips, soft palate, folds, and lung push, and the card says CHIMERA at commit `e33221d` plays them. Phoneme error on a recogniser was 1.9–3.1% on the card's test sentences. The card says that is not a listening test and that the voice is recognisably synthetic. The codec repo is Python plus the Rust engine ([takuma104/physical-modeling-voice-codec](https://github.com/takuma104/physical-modeling-voice-codec), 8 stars, MIT, last push 2026-11-26). CPU speed of the network: not measured.

**Code.** MIT, permissive. **Weights.** CC BY 4.0, attribution, not MIT/Apache/BSD. **Data used to train, not shipped as the voice:** Emilia-YODAS and LibriTTS-R CC BY 4.0, Common Voice Japanese CC0, TSP Simplified BSD, wav2vec2 Apache-2.0, hubert-base-jtube MIT. Samuel ([vvolhejn/samuel](https://github.com/vvolhejn/samuel), GPL-3.0, restrictive) was the other text-to-tract controller. Its seven Pink Trombone knobs have no velum. The [samuel-tts](https://huggingface.co/vvolhejn/samuel-tts) card does not state a weights license. Training speech is HiFiTTS-2, CC BY 4.0. UTMOS 2.02 is on that card. That is a predictor, not a MOS.

`parallel-cli` 0.10.4 installed and `parallel-cli auth --json` returned `authenticated: false`. The searches below are GitHub repository search plus the pages those hits and the web search opened. Hugging Face was searched the same way. Nothing here was listened to.

## 1. Ten lines on the stack we already have

1. The 7881 mouth is Piper `en_US-ljspeech-medium` only when `voice-stack/local-server` is built with `--features piper`. Without that feature the CPU mouth is an in-process tone. `GALION_MOUTH=native` (also `horbm` or `text`) selects `NativeMouth`, which speaks `horbm::TurnOut` `first_clause` then `rest` as text and returns no PCM (`voice-stack/local-server/src/mouth.rs`, `docs/horbm/foundations/S48-native-mouth.md`).
2. `crates/galion-source-filter` does not synthesise a word. On each 80 ms frame it shapes Piper or flite PCM with biquads: spectral tilt, an F1/F2 shift, dips at 250 Hz and 1.5 kHz, then exhale noise. Neutral controls leave the samples alone (`crates/galion-source-filter/src/lib.rs`).
3. Those four knobs are read off `horbm_breath::Frame`: open quotient, breathiness, nasal coupling, mouth openness. On one Linux Xeon-class host, release, full controls, the median was 32 833 ns per 24 kHz frame, RTF 0.000410 (`docs/horbm/foundations/F-mouth-source-filter.md`). That number is a filter, not a tract.
4. `horbm/crates/horbm-breath` plans phrase pauses and ticks relative lung volume, phase, flow, and relative subglottal pressure. Pressure is not cm H₂O. The same frame carries Fant open quotient, breathiness, nasal coupling, and mouth openness (`horbm/crates/horbm-breath/src/lib.rs`, `src/glottis.rs`). `horbm-e2e` calls `Lungs`. A search of `voice-stack/local-server` finds no `horbm_breath` call, so the 7881 mouth does not tick it.
5. `voice-stack/emotion-in` turns mic frames into a PAD target (YIN F0, RMS, syllable rate, pauses). Its README says the real `horbm` crate is not linked. The live brain stores `rate`, `energy`, `pitch_st`, and `pause_ms` from the empathy tick (`horbm/crates/horbm/src/brain.rs`).
6. `Brain::apply_prosody` multiplies rate and adds pause. It does not write a pitch contour. Duplex `ProsodyEar` reports `f0_hz` and does not build a `Heard` (`docs/horbm/PLAN-brain.md`). `galion-cascade` is the English ASR → reply → TTS lane, stubs included (`crates/galion-cascade/src/lib.rs`). It is not a body.
7. Lungs, already planned: relative volume, relative pressure, loudness, inhale noise, phrase groups (`docs/galion-voice-v2/symphony/LUNGS.md`, `horbm-breath`). Declination of F0 from falling pressure is specified there and is not a rendered contour. The source-filter does not read `pressure`.
8. Throat, already planned: Rd, open quotient, phonation label, spectral tilt, jitter and shimmer, optional Liljencrants–Fant pulse (`docs/galion-voice-v2/symphony/THROAT.md`, `tools/symphony/throat`). `horbm-breath` already computes the open quotient from Rd. It does not emit the pulse.
9. Mouth, already planned: F1–F3 direction, lip class, jaw open/mid/close, tongue front/back and high/low, as planning coordinates, not millimetres (`docs/galion-voice-v2/symphony/MOUTH.md`). The live filter only shifts F1 and F2.
10. Nose, already planned: `velum_open` from 0 to 1, a murmur, an A1–P0 direction whose slope ships at 0 (`docs/galion-voice-v2/symphony/NOSE.md`). `horbm-breath` carries `nasal_coupling` in 0..1. The filter renders that as two fixed dips. The string "HORBM interactive (12)" is not a file in this checkout. The nearest note is the 12 cross-cultural prosody categories in `docs/galion-voice-v2/symphony/ARTICULATION-V2-SPEC.md`.

## 2. What a candidate has to accept

One 80 ms `Frame` already has: relative `pressure`, `open_quotient`, `breathiness`, `nasal_coupling`, `mouth_openness`, plus `phase` / `volume` / `flow`. The symphony planners add, and do not yet radiate: tongue, lips, jaw, and a velum. Pitch on the live turn is one sentence offset in semitones, not a curve.

A body model plugs in by taking that frame and radiating PCM, or by emitting the three streams [FARGAN](https://arxiv.org/html/2405.21069) already eats: 18 Bark cepstra, a pitch period, and a voicing bit, at 10 ms. FARGAN stays the vocoder. This note does not propose rewriting it. The Xiph demo page states 600 MFLOPS and less than 1% of one laptop core ([Opus 1.5 demo](https://gitlab.xiph.org/xiph/opus-website/-/blob/b34047420fc435937925b04ea9fa58456d5f8aec/demo/opus-1.5/index.html)). The C code and the PyTorch trainer live in [xiph/opus](https://github.com/xiph/opus) (`dnn/torch/fargan/README.md`; 3397 stars; last push 2026-11-27; `COPYING` is a 3-clause BSD text; the GitHub license field is `NOASSERTION`). [xiph/LPCNet](https://github.com/xiph/LPCNet) (1224 stars, BSD-3-Clause, last push 2024-09-21) tells readers to switch to FARGAN and describes its own synthesis as about 3 GFLOP on a SIMD CPU.

## 3. Search misses, so they are not candidates

- GitHub repository search for `DiffVTL` in name, description, and readme returned `total_count: 0` on 2026-11-28. The differentiable tracts that did appear are [davidmarttila/vocal-tract-grad](https://github.com/davidmarttila/vocal-tract-grad) and [echen01/diffTLM](https://github.com/echen01/diffTLM), below.
- GitHub search for `TubeTalker` returned YouTube-chat projects, not Brad Story's airway model. The model is described as C compiled to a MATLAB mex, with a compute-time to real-time ratio of about 8:1 on a PC laptop or MacBook Air ([Story 2011 PDF](https://bpb-us-e2.wpmucdn.com/sites.arizona.edu/dist/f/80/files/2023/10/Story-2011_0-1.pdf)). No current public source tree was found. [LeTalker](https://sites.arizona.edu/sapl/research/le-talker/) is a different, slow MATLAB lumped-element fold model.
- GitHub search for `"EMA-to-speech"` matched email-to-speech repositories. The articulatory-feature vocoders that did appear are SPARC and STArK, below. They are neural decoders, not a CPU tract.

## 4. Candidates

Body columns are what the opened source actually names. A blank is **unknown**, not "absent."

### 4.1 Pink Trombone and the Rust ports

The control set used by the neural controller is seven numbers plus F0: `voiceness`, `intensity`, `tongueIndex`, `tongueDiameter`, `constrictionIndex`, `constrictionDiameter`, `lipDiameter`, and `log2(f0 / 187 Hz)` ([samuel-tts on Hugging Face](https://huggingface.co/vvolhejn/samuel-tts)). A small dataset lists the same family plus `throat_diam` ([mcamara/10-random-configurations-pink-trombone](https://huggingface.co/datasets/mcamara/10-random-configurations-pink-trombone)). Subglottal pressure in cm H₂O, a jaw, and a velum are not in that list. The card says the voice "sounds like a synthetic mouth." That is the author's description, not a MOS.

| Repo | Stars | Last push | License | Language | CPU | Body | Heard |
|---|---:|---|---|---|---|---|---|
| [zakaton/Pink-Trombone](https://github.com/zakaton/Pink-Trombone) | 231 | 2026-11-20 | GPL-3.0 | JavaScript | not measured; it is a browser instrument | the programmable Pink Trombone; exact slider list not opened | unknown |
| [lostmsu/pink-trombone](https://github.com/lostmsu/pink-trombone) | 34 | 2021-08-02 | MIT | Rust | not measured | README: two-dimensional digital waveguide of the Pink Trombone. Velum not named in the README that was opened | unknown |
| [sunsided/synthie-trombone](https://github.com/sunsided/synthie-trombone) | 3 | 2026-11-23 | EUPL-1.2 | Rust | release build is what the author says can keep up with the sound card; a debug build cannot. 96 000 steps per second of audio. No RTF number | tongue, up to four constrictions, velum; `VoiceSettings.nasality`. No cm H₂O | author: "between a vowel and a very confused trombone" |
| [PaulBatchelor/voc](https://github.com/PaulBatchelor/voc) | 155 | 2019-01-12 | none on the API (archived) | CWEB | a JACK demo is described; no RTF | Kelly–Lochbaum tube plus an LF glottis ([pbat.ch/proj/voc](https://pbat.ch/proj/voc/)). Project page says abandoned; pieces moved to sndkit | unknown |
| [vvolhejn/samuel](https://github.com/vvolhejn/samuel) | 129 | 2026-11-22 | GPL-3.0 | Python | not measured | predicts the seven Pink Trombone controls above. Not a second tract | "synthetic mouth" on the model card |
| [davidmarttila/vocal-tract-grad](https://github.com/davidmarttila/vocal-tract-grad) | 41 | 2023-07-16 | none on the API | Python | not measured; offline gradient descent | glottal source and tract area of Pink Trombone | a subjective test beat evolutionary search and a neural net at matching human vowels through Pink Trombone ([repo README](https://github.com/davidmarttila/vocal-tract-grad/)) |

Plug. `mouth_openness` → `tongueDiameter` and `lipDiameter`. `breathiness` and open quotient → `voiceness` (higher open quotient, less pressed; the scale is a knob, not a published map). `pressure` / `loudness_gain` → `intensity`. `pitch_st` plus the baseline centre → F0. `nasal_coupling` has a home only where a velum exists: synthie names one; the Samuel seven do not. Jaw has no pin. Do not also run `galion-source-filter` on the same samples. The waveguide is the filter. If the waveguide sounds thin, take its F0, a voicing bit, and 18 Bark cepstra of its frame and hand those to FARGAN. That is a feed, not a rewrite.

`lostmsu` is the MIT Rust port. [sunsided](https://github.com/sunsided/synthie-trombone) writes that the line-by-line port allocates on the audio path, which is why that author rewrote it. EUPL-1.2 is copyleft. Private use is allowed by the task. Putting it inside the MIT tree is a separate decision, and this note does not make it.

### 4.2 VocalTractLab

[TUD-STKS/VocalTractLabBackend-dev](https://github.com/TUD-STKS/VocalTractLabBackend-dev): 22 stars, C++, GPL-3.0, last push 2026-06-14. C API in `VocalTractLabApi.h` ([README](https://github.com/TUD-STKS/VocalTractLabBackend-dev)). Stable Windows build named on the site is 2.4, 5 December 2025, GPL ([VTL 2.4 manual](https://vocaltractlab.de/download-vocaltractlab/VTL2.4-manual.pdf), [download page](https://www.vocaltractlab.de/index.php?page=vocaltractlab-download)).

The manual is the body list. Geometric tract reduced to 19 controls (the 19 names were not copied out here). Phonetic layer: tongue height, tongue frontness, lip rounding, velum position, and three constriction degrees (bilabial, apico-alveolar, dorso-velar). Glottis: geometric models and a triangular two-mass model. Excitation for the frequency-domain vowel is the LF model. Time-domain view shows trachea (23 sections), glottis, oral tube, nasal cavity, and paranasal sinuses as Helmholtz resonators. Subglottal input impedance is a display, not a cm H₂O knob we measured. The manual says VTL is not yet a full text-to-speech system; connected speech comes from gestural scores or from phone sequences plus durations and pitch.

CPU. Marwitz, Stone, and Birkholz, ESSV 2018: after a Cholesky solver, synthesis reached a real-time factor of 2 on the PC hardware of that paper, down from about 4.5 ([PDF](https://www.vocaltractlab.de/publications/marwitz-2018-essv.pdf)). RTF 2 is slower than real time. No 2025 measurement was opened. [FBerthommier/covtl-console](https://github.com/FBerthommier/covtl-console) says the native synthesis holds one core for the whole job. Stars of that console were not fetched.

Heard. The manual describes synthesis and the site links example videos. No MOS figure was opened. Unknown as a listening result.

Plug. This is the only opened model that already has a subglottal system, a glottis, a velum, a tongue, lips, a jaw (through the geometric parameters), and a nose. `horbm-breath.pressure` would scale the model's lung drive. `open_quotient` would bias the LF or the geometric glottis, not replace VTL's own Rd. `nasal_coupling` would move velum position. `mouth_openness` is too poor for 19 geometric controls; the symphony tongue, lip, and jaw targets are the rest, and they are still directions with unknown millimetres. GPL-3.0 stays out of the MIT crates. Use it as the reference anatomy, or as an offline teacher that writes F0, voicing, and cepstra for FARGAN. [paul-krug/VocalTractLab-Python](https://github.com/paul-krug/VocalTractLab-Python) is 34 stars, GPL-3.0, last push 2025-05-07, a Python wrapper, alpha by its own README. [quantling/paule](https://github.com/quantling/paule) is 9 stars, GPL-3.0, last push 2025-03-27: it plans VTL control trajectories. Speed not measured.

### 4.3 CHIMERA

[takuma104/physical-modeling-voice-codec](https://github.com/takuma104/physical-modeling-voice-codec): 8 stars, Python, MIT, last push 2026-11-26. The model card [takuma104/pmvc-tts](https://huggingface.co/takuma104/pmvc-tts) says the network writes 21 channels at 100 frames per second for tongue, jaw, lips, soft palate, vocal folds, and how hard the lungs push, and that CHIMERA, named as Jameson Hodge's airway simulation, makes the sound. The card says CHIMERA is used unmodified and is MIT. The CHIMERA repository's star count was not fetched. CPU speed: not measured. Heard: the card does not report a MOS.

Plug. This vector is the closest public match to the planners we already have: lungs, folds, tongue, jaw, lips, velum. It is Python, so it does not sit on the 80 ms Rust tick until someone measures it. Same FARGAN feed as above if the physical waveform is the teacher and FARGAN is the radiator. [ludi-uni/voice-identity-experiments](https://github.com/ludi-uni/voice-identity-experiments) is 0 stars, license `NOASSERTION`, last push 2026-11-09, described as CHIMERA voice-identity experiments. [smulelabs/ctract](https://github.com/smulelabs/ctract) is 5 stars, MIT, Python, last push 2026-11-13: "an inverse articulatory synthesis solver for CHIMERA." Inversion, not the radiator.

### 4.4 Gnuspeech, Praat, Maeda

[Gnuspeech TRAcT manual 0.9](https://cspages.ucalgary.ca/~hilld/papers/tract-manual.pdf): eight oral tube radii, a velar opening, a nasal tube, and separate energy for voicing, whisper, frication, and breathy noise. Subglottal pressure as cm H₂O is not in the pages opened. Tongue, lips, and jaw are not the controls; the tube radii are. Speed: not measured in the pages opened.

Repos. [nygard/GnuSpeech](https://github.com/nygard/GnuSpeech): 47 stars, Objective-C, license `NOASSERTION`, last push 2015-09-16. [astoeckel/gnuspeech_trm](https://github.com/astoeckel/gnuspeech_trm): 12 stars, C++, GPL-3.0, last push 2024-01-16. [mym-br/gnuspeech_sa](https://github.com/mym-br/gnuspeech_sa): 11 stars, C++, GPL-3.0, last push 2024-12-27. [emer/gospeech](https://github.com/emer/gospeech): 3 stars, Go, BSD-3-Clause, last push 2024-01-22, from the earlier VocalTractLab search. Heard: unknown.

[Praat articulatory synthesis](https://www.fon.hum.uva.nl/praat/manual/Articulatory_synthesis.html): muscle targets on an Artword. The tutorial names `Lungs`, `Interarytenoid` (glottis), `LevatorPalatini` (nasopharyngeal port), `Masseter` (jaw), and `OrbicularisOris` (lips). The full muscle list was not copied. Physics: Boersma 1998, chapters 2 and 3, as that page cites. Speed, same page: a 0.5 s [əpə] took about 5 minutes on a 1997 computer and about 1 second on a 2019 computer. That 2019 figure is about twice real time, and it is one anecdote, not a benchmark table. License: GPL-3.0 or later ([praat.org license](https://praat.org/manual/License.html)). Code: [praat/praat.github.io](https://github.com/praat/praat.github.io), 2039 stars, C, last push 2026-11-27, license field null on the API. Heard: unknown. Plug: `pressure` → `Lungs`, open quotient → `Interarytenoid` only as a direction, `nasal_coupling` → lower `LevatorPalatini`, `mouth_openness` → `Masseter` inverted (open mouth, less masseter). Too slow on the cited 2019 machine for the 80 ms tick. A Praat run can still be the offline teacher for FARGAN features.

Maeda. [FBerthommier/Syllable_Synthesis](https://github.com/FBerthommier/Syllable_Synthesis): 2 stars, Python, MIT, last push 2025-05-27, "Articulatory Syllable Synthesis Using the Maeda Model." Which of Maeda's parameters the code exposes was not opened. Speed not measured. Heard: unknown. The original Maeda distribution was not found in this search.

### 4.5 Klatt and other formant ports

These are filters with formant knobs, not a tongue. They match the F1/F2 shift we already apply, and they are the honest CPU fallback if a waveguide fails the ear.

| Repo | Stars | Last push | License | Language | CPU | What it exposes |
|---|---:|---|---|---|---|---|
| [chdh/klatt-syn](https://github.com/chdh/klatt-syn) | 80 | 2026-06-26 | MIT | TypeScript | not measured | Klatt formant synthesizer. Parameter list not opened |
| [guestdaniel/tdklatt](https://github.com/guestdaniel/tdklatt) | 23 | 2018-05-06 | MIT | Python | not measured | Klatt in Python 3. Parameter list not opened |
| [TTWNO/klatt](https://github.com/TTWNO/klatt) | 3 | 2025-02-06 | Apache-2.0 | Rust, `no_std` with `libm` | not measured | README: speech-sounding samples from voice parameters, not text. The parameter struct was not opened |
| [yuanhao-chen-nyoeghau/klatt-dx](https://github.com/yuanhao-chen-nyoeghau/klatt-dx) | 0 | 2025-07-16 | none on the API | Rust | not measured | "Klatt Formant Synthesis Visualizer." Not opened past the search hit |
| [praat-enthusiast/KlattGrid-scripts](https://github.com/praat-enthusiast/KlattGrid-scripts) | 2 | 2022-08-23 | none on the API | Praat scripts | inherits Praat | voice-quality edits on KlattGrid. Not a synthesizer of its own |

Plug. Our F1/F2 targets and the tilt from open quotient become formant frequencies, bandwidths, and source tilt. `nasal_coupling` becomes a nasal formant or anti-formant if the port has one; TTWNO's README does not say that it does. `pressure` becomes amplitude. The formant frame's cepstrum, F0, and voicing are a legal FARGAN input. [ctoth/Qlatt](https://github.com/ctoth/Qlatt) is 13 stars, TypeScript, license none on the API, last push 2026-11-19: a WebAudio Klatt with a WASM worklet. Speed not measured.

### 4.6 Area-function and other small tracts

| Repo | Stars | Last push | License | Language | Note |
|---|---:|---|---|---|---|
| [Simon-Stone/AreaFunctionSynthesis](https://github.com/Simon-Stone/AreaFunctionSynthesis) | 0 | 2022-12-12 | GPL-3.0 | Makefile (search label) | "speech from a one-dimensional model of the vocal tract area function." Speed not measured. Parameters not opened |
| [kinoh/VoiceSynthesis](https://github.com/kinoh/VoiceSynthesis) | 8 | 2014-02-12 | MIT | C++ | search description: "Real-time articulatory synthesizer." No RTF number in the search hit. Body parameters not opened |
| [audiojs/voice](https://github.com/audiojs/voice) | 1 | 2026-09-14 | NOASSERTION | JavaScript | umbrella for vocal-tract, voder, and glottal-source atoms. Not opened past the search hit |
| [INCzipper/DreamTract](https://github.com/INCzipper/DreamTract) | 0 | 2025-07-19 | GPL-2.0 | C++ | "another perspective on vocal synthesis." Not opened |
| [Jazvie/sf_vocoder](https://github.com/Jazvie/sf_vocoder) | 0 | 2025-04-08 | none on the API | Python | "WIP source-filter vocoder." Not a body |
| [PapayaResearch/vocaltrax](https://github.com/PapayaResearch/vocaltrax) | 4 | 2025-06-03 | MIT | Python | NeurIPS 2024 Audio Imagination: articulatory synthesis by optimization, JAX. Offline. Not a 80 ms tick |

`kinoh/VoiceSynthesis` is the small MIT C++ hit that claims real time in its description. The claim has no number attached. Treat the speed as not measured until the binary is timed.

### 4.7 Neural source-filter, DDSP, differentiable tubes

These take acoustic features or invert a tube. They do not replace `horbm-breath`.

[magenta/ddsp](https://github.com/magenta/ddsp): 3406 stars, Python, Apache-2.0, last push 2026-10-19. Harmonic-plus-noise synthesizer. The controls that match us are F0 and loudness, which we already have as `pitch_st` and `loudness_gain`. No tongue, velum, or subglottal pressure. CPU speed: not measured here. Our own articulation note already set it aside for cloning ([ARTICULATION-LAYER.md](../../galion-voice-v2/symphony/ARTICULATION-LAYER.md)). A DDSP harmonic frame can be analysed into cepstra for FARGAN; that is a second vocoder in front of the one we would keep, so it is not the first test.

[nii-yamagishilab/project-NN-Pytorch-scripts](https://github.com/nii-yamagishilab/project-NN-Pytorch-scripts): 367 stars, Python, BSD-3-Clause, last push 2026-09-04. `project/01-nsf` holds cyclic-noise NSF, hn-NSF, and hn-sinc-NSF ([MaxMax2016/nsf-hifigan overview](https://github.com/MaxMax2016/nsf-hifigan), which describes that tree). Wang, Takaki, and Yamagishi: the NSF models generated waveforms at least 100 times faster than their WaveNet vocoder, and the best model was comparable to WaveNet on a single-speaker Japanese corpus ([arXiv:1904.12088](https://arxiv.org/abs/1904.12088)). Absolute CPU RTF: unknown. Inputs are acoustic features (F0 and a spectrum), not articulators. [Takaaki-Saeki/simplified_neural_source_filter](https://github.com/Takaaki-Saeki/simplified_neural_source_filter): 14 stars, MIT, Python, last push 2021-08-04. [34j/neural-source-filter](https://github.com/34j/neural-source-filter): 7 stars, BSD-3-Clause, archived, last push 2026-11-02. [proger/nsf](https://github.com/proger/nsf): 3 stars, MIT, last push 2025-11-11. [uthree/oscillators](https://github.com/uthree/oscillators): 0 stars, MIT, last push 2024-08-27, "oscillator implementations for neural source filter models." None of these expose a velum.

[echen01/diffTLM](https://github.com/echen01/diffTLM): 23 stars, Python, MIT, last push 2026-11-25. NeurIPS 2026. Differentiable acoustic tube. The project page says frequency-domain simulation was 70× faster than time-domain wave solvers on an RTX 4090 ([echen01.github.io/vocal-tract](https://echen01.github.io/vocal-tract/)). That is a GPU figure. CPU RTF: not measured. The fit estimates a glottal pulse and then a tube area. It is an inverter and a teacher, not the 80 ms mouth. Its area function could be rendered by a CPU waveguide, or its waveform could be analysed into FARGAN features. [articulatory/articulatory](https://github.com/articulatory/articulatory): 58 stars, Python, Apache-2.0, last push 2024-02-14, "Deep Articulatory Synthesis and Inversion." The README body was not opened, so its controls and speed are unknown.

SPARC and STArK decode articulatory features with a neural vocoder. [Lab-MSP/stark-large](https://huggingface.co/Lab-MSP/stark-large) says STArK resynthesises with the SPARC vocoder. [nzxyin/sparc-wavenext-24k](https://huggingface.co/nzxyin/sparc-wavenext-24k) takes 12 EMA channels plus F0, loudness, and periodicity at 50 Hz. That is a GPU-class vocoder on top of an inversion we already run out of process (`tools/symphony/articulation`). It does not take `horbm-breath` pressure. CPU speed: not measured. Code repo [Berkeley-Speech-Group/Speech-Articulatory-Coding](https://github.com/Berkeley-Speech-Group/Speech-Articulatory-Coding) is already the one the articulation layer cites. Not a new radiator.

### 4.8 LF glottis, already ours

The LF pulse and the Rd regressions are already written in `tools/symphony/throat` from Fant, Liljencrants and Lin (1985) and Fant and Kruckenberg (1996), as that note cites, and `horbm-breath` already maps Rd to open quotient. VTL's frequency-domain vowel uses the same LF model ([manual](https://vocaltractlab.de/download-vocaltractlab/VTL2.4-manual.pdf)). Voc's page says its excitation is LF ([pbat.ch/proj/voc](https://pbat.ch/proj/voc/)). A new LF library would duplicate the throat crate. The missing piece is the tract in front of that pulse.

## 5. License pair for every candidate

Permissive = MIT, Apache-2.0, or BSD. Restrictive = copyleft. A private laptop proof may use either. This table is so a later product choice does not have to re-open the pages.

| Candidate | Code | Weights | Data | Mark |
|---|---|---|---|---|
| [jamesondh/chimera-vocal-synth](https://github.com/jamesondh/chimera-vocal-synth) | MIT | none | CMUdict BSD-style text; mesh CC0 per README; fonts not opened | code permissive |
| [sunsided/synthie-trombone](https://github.com/sunsided/synthie-trombone) | EUPL-1.2 | none | none stated | restrictive |
| [lostmsu/pink-trombone](https://github.com/lostmsu/pink-trombone) | MIT | none | none | permissive |
| [zakaton/Pink-Trombone](https://github.com/zakaton/Pink-Trombone) | GPL-3.0 | none | none | restrictive |
| [PaulBatchelor/voc](https://github.com/PaulBatchelor/voc) | not on the API (archived) | none | none | not stated |
| [vvolhejn/samuel](https://github.com/vvolhejn/samuel) | GPL-3.0 | not stated on [hf:vvolhejn/samuel](https://huggingface.co/vvolhejn/samuel) | HiFiTTS-2 is named on the TTS card, not on this controller card | code restrictive; weights not stated |
| [vvolhejn/samuel-tts](https://huggingface.co/vvolhejn/samuel-tts) | GPL-3.0 for the Samuel hook; Pocket TTS training commit cited as MIT | not stated | HiFiTTS-2 CC BY 4.0; tokenizer CC BY 4.0 | code restrictive; data attribution |
| [davidmarttila/vocal-tract-grad](https://github.com/davidmarttila/vocal-tract-grad) | not on the API | none seen | none seen | not stated |
| [TUD-STKS/VocalTractLabBackend-dev](https://github.com/TUD-STKS/VocalTractLabBackend-dev) | GPL-3.0 | none | speaker files in the GPL download; separate data license not found | restrictive |
| [paul-krug/VocalTractLab-Python](https://github.com/paul-krug/VocalTractLab-Python) | GPL-3.0 | none | inherits VTL | restrictive |
| [quantling/paule](https://github.com/quantling/paule) | GPL-3.0 | none seen | none seen | restrictive |
| [takuma104/physical-modeling-voice-codec](https://github.com/takuma104/physical-modeling-voice-codec) | MIT | see pmvc-tts | see pmvc-tts | code permissive |
| [takuma104/pmvc-tts](https://huggingface.co/takuma104/pmvc-tts) | MIT (the engine is CHIMERA) | CC BY 4.0 | train: CC BY 4.0, CC0, Simplified BSD, Apache-2.0, MIT, as the card lists | weights attribution, not MIT/Apache/BSD |
| [nygard/GnuSpeech](https://github.com/nygard/GnuSpeech) | API `NOASSERTION` | none | posture data not opened | not stated |
| [astoeckel/gnuspeech_trm](https://github.com/astoeckel/gnuspeech_trm) | GPL-3.0 | none | none seen | restrictive |
| [mym-br/gnuspeech_sa](https://github.com/mym-br/gnuspeech_sa) | GPL-3.0 | none | none seen | restrictive |
| [emer/gospeech](https://github.com/emer/gospeech) | BSD-3-Clause | none | none seen | permissive |
| [praat/praat.github.io](https://github.com/praat/praat.github.io) | GPL-3.0 or later ([praat.org](https://praat.org/manual/License.html)); API field null | none | none | restrictive |
| [FBerthommier/Syllable_Synthesis](https://github.com/FBerthommier/Syllable_Synthesis) | MIT | not opened | not opened | code permissive |
| [chdh/klatt-syn](https://github.com/chdh/klatt-syn) | MIT | none | none | permissive |
| [guestdaniel/tdklatt](https://github.com/guestdaniel/tdklatt) | MIT | none | none | permissive |
| [TTWNO/klatt](https://github.com/TTWNO/klatt) | Apache-2.0 | none | `reference-implementation/` license not opened | code permissive |
| [yuanhao-chen-nyoeghau/klatt-dx](https://github.com/yuanhao-chen-nyoeghau/klatt-dx) | not on the API | none seen | none seen | not stated |
| [ctoth/Qlatt](https://github.com/ctoth/Qlatt) | not on the API | none seen | none seen | not stated |
| [praat-enthusiast/KlattGrid-scripts](https://github.com/praat-enthusiast/KlattGrid-scripts) | not on the API | none | runs inside Praat (GPL) | not stated; host restrictive |
| [Simon-Stone/AreaFunctionSynthesis](https://github.com/Simon-Stone/AreaFunctionSynthesis) | GPL-3.0 | none | none seen | restrictive |
| [kinoh/VoiceSynthesis](https://github.com/kinoh/VoiceSynthesis) | MIT | none | none seen | permissive |
| [audiojs/voice](https://github.com/audiojs/voice) | API `NOASSERTION` | none seen | none seen | not stated |
| [INCzipper/DreamTract](https://github.com/INCzipper/DreamTract) | GPL-2.0 | none seen | none seen | restrictive |
| [Jazvie/sf_vocoder](https://github.com/Jazvie/sf_vocoder) | not on the API | none seen | none seen | not stated |
| [PapayaResearch/vocaltrax](https://github.com/PapayaResearch/vocaltrax) | MIT | none seen (an optimizer) | not opened | code permissive |
| [magenta/ddsp](https://github.com/magenta/ddsp) | Apache-2.0 | not opened | not opened | code permissive; weights not stated |
| [nii-yamagishilab/project-NN-Pytorch-scripts](https://github.com/nii-yamagishilab/project-NN-Pytorch-scripts) | BSD-3-Clause | pretrained license not stated on the pages opened | not stated | code permissive; weights not stated |
| [Takaaki-Saeki/simplified_neural_source_filter](https://github.com/Takaaki-Saeki/simplified_neural_source_filter) | MIT | not stated | not stated | code permissive |
| [34j/neural-source-filter](https://github.com/34j/neural-source-filter) | BSD-3-Clause | not stated | not stated | code permissive |
| [proger/nsf](https://github.com/proger/nsf) | MIT | not stated | not stated | code permissive |
| [uthree/oscillators](https://github.com/uthree/oscillators) | MIT | none | none | permissive |
| [echen01/diffTLM](https://github.com/echen01/diffTLM) | MIT | none seen (a fitter) | not opened | code permissive |
| [articulatory/articulatory](https://github.com/articulatory/articulatory) | Apache-2.0 | not opened | not opened | code permissive; weights not stated |
| [Berkeley-Speech-Group/Speech-Articulatory-Coding](https://github.com/Berkeley-Speech-Group/Speech-Articulatory-Coding) | PyPI lists MIT ([0.1.0](https://pypi.org/project/speech-articulatory-coding/)); GitHub API license is null | [HF card](https://huggingface.co/cheoljun95/Speech-Articulatory-Coding) states no license | LibriTTS-R and others named as training sets; their licenses were not re-opened | code permissive on PyPI; weights not stated. UC Berkeley lists SPARC as patent pending ([tech transfer](https://techtransfer.universityofcalifornia.edu/NCD/33956.html)), which is not a copyright license |
| [Lab-MSP/STArK](https://github.com/Lab-MSP/STArK) | README says original code is MIT; API field `NOASSERTION`; `src/tts/sparc/` has its own terms | [HF card](https://huggingface.co/Lab-MSP/stark-large) license not opened | not opened | code claim permissive, API not stated |
| [nzxyin/sparc-wavenext-24k](https://huggingface.co/nzxyin/sparc-wavenext-24k) | not opened | not opened | card says trained on LibriTTS-R (CC BY 4.0) | weights not stated; data attribution |
| [smulelabs/ctract](https://github.com/smulelabs/ctract) | MIT | none (a solver) | none seen | permissive |
| [ludi-uni/voice-identity-experiments](https://github.com/ludi-uni/voice-identity-experiments) | API `NOASSERTION` | not opened | not opened | not stated |
| [xiph/opus](https://github.com/xiph/opus) FARGAN | `COPYING` is 3-clause BSD; API `NOASSERTION` | tables in the same tree; no second license found | none | permissive on the text that was read |
| [xiph/LPCNet](https://github.com/xiph/LPCNet) | BSD-3-Clause | no separate weights license found | none seen | permissive |

## 6. What changed in the rank

The first note put synthie first because it was the Rust tract that named a velum. CHIMERA was missed. It is the larger Rust airway, MIT, and it publishes a core-load number. Synthie stays the small EUPL alternative. VocalTractLab stays the offline anatomy check. Klatt stays the formant fallback. FARGAN stays the vocoder and is not rewritten.

Praat and TubeTalker still fail a live tick on the numbers that were opened (about twice real time in one 2019 anecdote, and about 8:1 in 2011). DDSP, NSF, diffTLM, SPARC, and STArK stay off the first bench: they are feature vocoders or inverters, and a CPU real-time factor for them was not measured here. diffTLM's 70× figure is against a time-domain solver on an RTX 4090 ([project page](https://echen01.github.io/vocal-tract/)).

## Sources

- [VTL 2.4 manual](https://vocaltractlab.de/download-vocaltractlab/VTL2.4-manual.pdf) (manual dated 5 Dec 2025 in the file)
- [VTL download](https://www.vocaltractlab.de/index.php?page=vocaltractlab-download)
- [VocalTractLabBackend-dev](https://github.com/TUD-STKS/VocalTractLabBackend-dev)
- [Marwitz, Stone, Birkholz 2018, ESSV](https://www.vocaltractlab.de/publications/marwitz-2018-essv.pdf)
- [paul-krug/VocalTractLab-Python](https://github.com/paul-krug/VocalTractLab-Python)
- [quantling/paule](https://github.com/quantling/paule)
- [covtl-console](https://github.com/FBerthommier/covtl-console)
- [zakaton/Pink-Trombone](https://github.com/zakaton/Pink-Trombone)
- [lostmsu/pink-trombone](https://github.com/lostmsu/pink-trombone)
- [sunsided/synthie-trombone](https://github.com/sunsided/synthie-trombone)
- [PaulBatchelor/voc](https://github.com/PaulBatchelor/voc) and [project page](https://pbat.ch/proj/voc/)
- [vvolhejn/samuel](https://github.com/vvolhejn/samuel) and [samuel-tts](https://huggingface.co/vvolhejn/samuel-tts)
- [Pink Trombone parameter dataset](https://huggingface.co/datasets/mcamara/10-random-configurations-pink-trombone)
- [vocal-tract-grad](https://github.com/davidmarttila/vocal-tract-grad/)
- [Story 2011 TubeTalker PDF](https://bpb-us-e2.wpmucdn.com/sites.arizona.edu/dist/f/80/files/2023/10/Story-2011_0-1.pdf)
- [Story 2013, PMC](https://pmc.ncbi.nlm.nih.gov/articles/PMC3596841/)
- [LeTalker](https://sites.arizona.edu/sapl/research/le-talker/)
- [TubeTalker demos](https://sites.arizona.edu/sapl/research/tube-talker-speech-synthesis-demonstrations/)
- [Gnuspeech TRAcT manual](https://cspages.ucalgary.ca/~hilld/papers/tract-manual.pdf)
- [nygard/GnuSpeech](https://github.com/nygard/GnuSpeech)
- [astoeckel/gnuspeech_trm](https://github.com/astoeckel/gnuspeech_trm)
- [Praat articulatory synthesis](https://www.fon.hum.uva.nl/praat/manual/Articulatory_synthesis.html)
- [Praat license](https://praat.org/manual/License.html)
- [praat/praat.github.io](https://github.com/praat/praat.github.io)
- [FBerthommier/Syllable_Synthesis](https://github.com/FBerthommier/Syllable_Synthesis)
- [chdh/klatt-syn](https://github.com/chdh/klatt-syn)
- [TTWNO/klatt](https://github.com/TTWNO/klatt)
- [FARGAN paper](https://arxiv.org/html/2405.21069)
- [FARGAN README in opus](https://github.com/xiph/opus/blob/main/dnn/torch/fargan/README.md)
- [Opus 1.5 demo text](https://gitlab.xiph.org/xiph/opus-website/-/blob/b34047420fc435937925b04ea9fa58456d5f8aec/demo/opus-1.5/index.html)
- [xiph/opus](https://github.com/xiph/opus) and [xiph/LPCNet](https://github.com/xiph/LPCNet)
- [takuma104/physical-modeling-voice-codec](https://github.com/takuma104/physical-modeling-voice-codec)
- [pmvc-tts model card](https://huggingface.co/takuma104/pmvc-tts)
- [smulelabs/ctract](https://github.com/smulelabs/ctract)
- [magenta/ddsp](https://github.com/magenta/ddsp)
- [NSF paper](https://arxiv.org/abs/1904.12088)
- [nii-yamagishilab/project-NN-Pytorch-scripts](https://github.com/nii-yamagishilab/project-NN-Pytorch-scripts)
- [echen01/diffTLM](https://github.com/echen01/diffTLM) and [project page](https://echen01.github.io/vocal-tract/)
- [articulatory/articulatory](https://github.com/articulatory/articulatory)
- [STArK checkpoint card](https://huggingface.co/Lab-MSP/stark-large)
- [SPARC WaveNeXt card](https://huggingface.co/nzxyin/sparc-wavenext-24k)
- [PapayaResearch/vocaltrax](https://github.com/PapayaResearch/vocaltrax)
- [Simon-Stone/AreaFunctionSynthesis](https://github.com/Simon-Stone/AreaFunctionSynthesis)
- [kinoh/VoiceSynthesis](https://github.com/kinoh/VoiceSynthesis)
- [jamesondh/chimera-vocal-synth](https://github.com/jamesondh/chimera-vocal-synth) and [docs/rust-engine.md](https://github.com/jamesondh/chimera-vocal-synth/blob/main/docs/rust-engine.md)
- [CMUdict license file in that repo](https://github.com/jamesondh/chimera-vocal-synth/blob/main/public/data/CMUDICT-LICENSE.txt)
- [SPARC on PyPI](https://pypi.org/project/speech-articulatory-coding/)
- [UC Berkeley SPARC tech listing](https://techtransfer.universityofcalifornia.edu/NCD/33956.html)
- [Lab-MSP/STArK](https://github.com/Lab-MSP/STArK)
