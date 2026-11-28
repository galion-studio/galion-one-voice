# A — Expressive TTS that can run on a CPU (2026-11-28)

Research only. No product code, no pull request, no WAV, no clone, no dataset, no index, no HORBM card. No license file in this repo was edited. Private laptop proof of concept may use any license below, including non-commercial, research-only, GPL, and closed weights. Product use is a later decision.

**Permissive** in this note means MIT, Apache-2.0, or BSD only. Anything else is named and marked **not permissive**. A real-time factor (RTF) is inference time divided by audio duration unless the source uses the words differently, and those cases are quoted. A number without a machine in the source is not treated as a laptop result. Snapdragon RTF: not measured for every engine below. GitHub star counts and last-push dates were read from the GitHub API on 2026-11-28.

## Recommendations

### 1. First laptop test: Matcha-TTS English, the sherpa-onnx icefall pack, next to today's Piper

**Why.** It is the only quality acoustic model in this search with a published CPU RTF under 1 on a weak ARM board, a paper listening test that beat VITS, and knobs that map onto the rate and variance we already send the mouth. On a Raspberry Pi 4 Model B Rev 1.5, sherpa-onnx reports `matcha-icefall-en_US-ljspeech` at RTF 0.941 (1 thread), 0.561 (2), 0.451 (3), 0.411 (4). That is faster than real time on that board, so a laptop CPU is the right next measurement, not a guess that it will be. The ICASSP paper's own RTF is a GPU number: all experiments on NVIDIA RTX 3090s, MAT-10 (10 ODE steps, 18.2M parameters) RTF 0.038 ± 0.019 including vocoding, MOS 3.84 ± 0.08, against VITS RTF 0.074 ± 0.083 and MOS 3.71 ± 0.08. Do not quote the 0.038 as a CPU figure. The CLI exposes speaking rate, temperature, and Euler steps. The acoustic model emits a mel; sherpa's pack vocodes it. Waveform out can go through `galion-source-filter` the way Piper PCM does. It does not emit FARGAN features.

**Licenses.** Code [shivammehta25/Matcha-TTS](https://github.com/shivammehta25/Matcha-TTS) is MIT (permissive). The sherpa ONNX card [csukuangfj/matcha-icefall-en_US-ljspeech](https://huggingface.co/csukuangfj/matcha-icefall-en_US-ljspeech) is `license: apache-2.0` (permissive) and says it was trained on [LJ Speech](https://keithito.com/LJ-Speech-Dataset/), which that page calls public domain. The original Matcha checkpoint zip on the author's Drive was not given a separate license line in the README I read.

**Other options considered.** Kokoro-82M has the stronger naturalness reputation and a real style-vector blend, but the same sherpa Pi 4 table puts `kokoro-multi-lang-v1_0` at RTF 3.191 on 4 threads and 7.635 on 1 thread, which is slower than real time on that ARM board. Laptop RTF for Kokoro was not measured in the official card. Pocket TTS has the clearest laptop speed quote and weaker prosody knobs, and its weights are CC-BY-4.0, not MIT/Apache/BSD. Supertonic has breath tags and an OpenRAIL-M weight license. FastSpeech 2 has the pitch/energy/duration ratios we want and no published CPU RTF. NeuTTS-2E has six emotion labels and no full-pipeline RTF. Kitten pico claims a phone CPU without a number; the expressive 1.7B weights are a community license with a revenue cap.

### 2. Second laptop test, only if Matcha is too flat: Kokoro-82M ONNX, and measure RTF before believing it

**Why.** The Hugging Face card describes an 82M decoder-only StyleTTS 2 model: no diffusion, ISTFTNet, Apache-2.0 weights, phoneme input, a `speed` argument, and 24 kHz audio. [Kokoros](https://github.com/lucasjinreal/Kokoros) adds Rust inference and style mixing (`af_sky.4+af_nicole.5`). That is the expressive upgrade past Piper's noise scales. It is not the first test because the only CPU RTF I found is the Pi 4 table above, and that table fails "faster than real time" on that board. A laptop might pass. That is a hypothesis until this machine prints a number.

**Licenses.** Code [hexgrad/kokoro](https://github.com/hexgrad/kokoro) Apache-2.0 (permissive). Weights [hexgrad/Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) `license: apache-2.0` (permissive). The card also lists training audio under CC BY 3.0 (Koniwa, under 1 hour) and CC BY 4.0 (SIWIS, under 11 hours). Those are dataset licenses, not a second weight license. espeak-ng, used as the G2P fallback, is GPL-3.0 (not permissive) and should stay out of process, as Piper already is. Kokoros code is Apache-2.0 (permissive). [kokoro-onnx](https://github.com/thewh1teagle/kokoro-onnx) code is MIT (permissive).

**Other options considered.** Full StyleTTS 2 is the parent model and has no CPU RTF; its pretrained-model terms are a disclosure rule, not MIT. MeloTTS's README says "CPU real-time" with no number, and sherpa's `vits-melo-tts-zh_en` is RTF 2.518–6.727 on the same Pi 4. F5-TTS is faster than real time on an L20 GPU (RTF 0.0394–0.1467) and the weights are CC-BY-NC-4.0.

### 3. Third, private only, if the test is breath and tags: Supertonic 3

**Why.** The archived README lists ten inline tags, including `<laugh>`, `<breath>`, and `<sigh>`, 31 languages, 44.1 kHz, ONNX, and a Rust example. Those tags are the closest ready-made hook to `horbm-breath` pause slots and exhale noise. The repo is archived (development ended). The e-reader line "average RTF of 0.3×" on an Onyx Boox Go 6 does not define whether × means academic RTF or times real-time, so it is not used as a pass. A Raspberry Pi video is claimed; no Pi RTF number is printed in the text I read.

**Licenses.** Sample code MIT (permissive), stated on the model card and the GitHub LICENSE. Weights [supertone-oss-archive/supertonic-3](https://huggingface.co/supertone-oss-archive/supertonic-3) are OpenRAIL-M (`license: openrail`). That is not MIT/Apache/BSD. The card points at an OpenRAIL-M LICENSE file. I did not paste that file. Treat the weights as use-restricted until someone reads it.

**Other options considered.** seslen-tts has nine emotions, question intonation, and an author laptop RTF of about 0.2–0.4, and it is Turkish, with weights CC-BY-SA-4.0. KittenTTS 2 (1.7B) has `[emotion]` tags and no CPU RTF number, and those weights are the Stellon Labs Community License. vox-tts's lite path (Kokoro or Piper plus TD-PSOLA) is the author's 5–13× real time claim; the expressive Chatterbox path is the author's 0.3–0.5×, which is slower than real time.

### 4. Keep Piper `en_US-ljspeech-medium` as the control, not the upgrade

**Why.** It is the mouth this tree already runs. sherpa-onnx on the same Pi 4 measures `en_US-lessac-medium` at RTF 0.357 on 4 threads and 0.774 on 1 thread, and `vits-piper-en_US-libritts_r-medium` at 0.357 and 0.790. Controls in the archived C++ reader are `length_scale` (default 1), `noise_scale` (default 0.667), `noise_w` (default 0.8), plus `sentence_silence`, `volume`, and raw phonemes in `[[ ]]`. Pitch in semitones and energy are applied after synthesis in this repo (`EmotiveShaper`, `moment_voice`). That is sentence-level, not per phoneme, and not an emotion embedding.

**Licenses.** Current engine [OHF-Voice/piper1-gpl](https://github.com/OHF-Voice/piper1-gpl) is GPL-3.0-or-later (not permissive). Archived [rhasspy/piper](https://github.com/rhasspy/piper) code is MIT (permissive). The project says it grants no license of its own over voice models. The `en_US-ljspeech-medium` MODEL_CARD says the dataset is public domain and the voice was trained from scratch. Piper also says that License line is the dataset only, not a weights grant. `en_US-lessac-medium` was trained from scratch on the Lessac Blizzard 2013 corpus, whose terms the Piper page summarises as research and exploration, excluding commercial use of the resulting synthesis. espeak-ng is GPL-3.0.

**Other options considered.** Silero has SSML and a non-commercial license, and no RTF in the README section I used. Replacing Piper with Kokoro or Supertonic before a laptop RTF is measured would skip the only CPU number we can already trust.

### 5. Do not rewrite FARGAN, and do not expect these engines to feed it

**Why.** [FARGAN](https://arxiv.org/abs/2405.21069) is a vocoder. The paper says its acoustic features, as for LPCNet, are 18 Bark-frequency cepstral coefficients, a pitch period, and a voicing indicator, at about 600 MFLOPS. The [LPCNet README](https://github.com/xiph/LPCNet) tells users to switch to FARGAN and points at the PyTorch and C code inside the Opus tree. This checkout has no FARGAN string. None of the TTS engines below document an export of those three features. Matcha, FastSpeech 2, F5, and E2 emit a mel. A mel can feed HiFi-GAN or Vocos. It is not a FARGAN feature file. Building a BFCC front-end would be a new vocoder path. This note does not propose one.

## What this tree can already hand an engine

Ten lines.

1. The live mouth is Piper `en_US-ljspeech-medium` on CPU, or an in-process tone when the `piper` feature is off. `GALION_MOUTH=native` (`horbm` or `text`) selects `NativeMouth`, which sends `TurnOut.first_clause` then `rest` as text and returns no PCM until an MIT or Apache-2.0 speaker is linked.
2. `MouthCue` on that speak call is mood (arousal, valence, dominance), `rate`, `energy`, `pitch_st`, and `pause_ms`.
3. `horbm-voice` `VoiceControls` adds Piper spawn scales `length_scale`, `noise_scale`, `noise_w`, and `sentence_silence_s`, plus `pitch_st`, `energy`, `pre_pause_ms`, `rate` (`1/length_scale`), and a breath place (silence before an inhale, silence after an exhale). The warm Piper process reads the three scales once, at spawn.
4. `galion-emotion` `ProsodyControl` clamps pitch ±4 st, pitch range 0.5–1.5, rate 0.8–1.2, energy 0.6–1.2, warmth 0–1, pre-pause ≤ 400 ms.
5. `horbm-breath` plans pauses (`at_byte`, air vs punctuation) from arousal, energy, fatigue, and health, and each 80 ms frame carries phase, flow, pressure, Fant open quotient, breathiness, nasal coupling, and mouth openness. Nothing in `voice-stack/local-server` calls it. `SpeechStack::set_mouth_moment` exists and has no caller in this tree. The lungs are not on the live mouth.
6. `galion-source-filter` shapes Piper or flite PCM after the fact: spectral tilt, F1/F2, two nasal dips, exhale noise. It does not synthesise words. Neutral controls copy the samples.
7. `emotion-in` reads the mic (YIN pitch, RMS, syllable rate, pauses) into a PAD target. `synth.rs` is sine, bursts, and amplitude modulation for tests. It is not a voice.
8. `galion-cascade` `Tts::synth` takes text and a language tag. It has no prosody argument. The mock writes silence.
9. HORBM `MoodMeta` on a turn is arousal, valence, dominance, empathy `e`, intent, rate, energy, `pitch_st`, and `pause_ms`. Cards speak a stored clause. A miss is `I don't know.`
10. I found no note titled "HORBM interactive (12)". The PersonaPlex and RL notes that do exist (`docs/galion-voice-v2/PERSONAPLEX-REANCHOR.md`, `docs/galion-context/2026-11-08/11-personaplex-indoor-rl.md`) are a plan. They say PersonaPlex-7B was not measured on this box, and indoor RL is not started. They are not a CPU TTS engine.

An engine that helps has to accept, at minimum, a per-utterance rate, a pitch offset in semitones, an energy or gain, a pause list in milliseconds or byte offsets, and a place to insert silence for an inhale. Per-phoneme pitch, energy, and duration, an emotion vector, SSML, or a style token are better when the engine actually has them. Breath noise, nasality, and open quotient stay in the source-filter after the waveform, unless the engine already emits those.

## Candidates

Stars and `pushed_at` are GitHub API fields from 2026-11-28. RTF is "not measured" when this pass found no number.

### Matcha-TTS

- Repo: [shivammehta25/Matcha-TTS](https://github.com/shivammehta25/Matcha-TTS). 1,374 stars. Last push 2026-11-16. Python.
- Code license: MIT. Permissive.
- Weights / data: sherpa ONNX card Apache-2.0 (permissive). Training data LJ Speech, public domain as stated by Keith Ito. Original author checkpoints: no separate license line found in the README.
- CPU RTF: Pi 4, sherpa, English LJSpeech pack, 0.411 at 4 threads, 0.941 at 1 thread ([sherpa RTF table](https://k2-fsa.github.io/sherpa/onnx/tts/pretrained_models/rtf.html)). Paper RTF is RTX 3090, not CPU ([arXiv:2309.03199](https://arxiv.org/abs/2309.03199)).
- Mobile: the Pi 4 number is the ARM evidence. Android packaging exists inside sherpa-onnx (prebuilt APKs are listed on the sherpa README). Snapdragon RTF: not measured.
- Controls: `--speaking_rate`, `--temperature` (paper uses 0.667), `--steps` (NFE). No emotion embedding. No SSML. No per-phoneme pitch API in the README.
- Plug-in: map `MouthCue.rate` to speaking rate, `noise_scale` loosely to temperature, pauses from `horbm-breath` as silence around the waveform, then source-filter. Mel could feed a mel vocoder. It cannot feed FARGAN without a new feature front-end.
- Risk: the icefall voice is one LJSpeech speaker, so it will not sound like a multi-style actor. ODE step count trades MOS for speed in the paper (MAT-2 MOS 3.65, MAT-10 MOS 3.84, both on GPU).

### sherpa-onnx (the runtime, not a voice)

- Repo: [k2-fsa/sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx). 16,295 stars. Last push 2026-11-28. C++, with Rust examples for VITS, Pocket, and Supertonic in the code search.
- Code license: Apache-2.0. Permissive.
- Weights / data: none of its own. Each pack keeps the upstream license (Piper cards, Kokoro Apache-2.0, Matcha card Apache-2.0, and so on).
- CPU RTF: the Pi 4 table is the measurement. It also ships Pocket and Supertonic example scripts. Those rows are not in the Pi 4 table I parsed.
- Mobile: README lists Android, iOS, HarmonyOS, Raspberry Pi, and RISC-V. [HayaiTTS](https://github.com/HayaiApp/HayaiTTS) (103 stars, last push 2026-11-23, GitHub license field `NOASSERTION`) says it ships Piper, Kokoro, and Kitten voices through sherpa-onnx on Android. That is packaging evidence, not an RTF.
- Controls: whatever the loaded model exposes (`speed` for some VITS models). No shared emotion API.
- Plug-in: out-of-process ONNX, same shape as today's Piper process, so ONNX Runtime stays out of the Galion binary.
- Risk: a model that is fast on a laptop can still be over 1.0 RTF on a Pi 4. Kokoro in this table is that case.

### Piper and piper1-gpl

- Repos: [OHF-Voice/piper1-gpl](https://github.com/OHF-Voice/piper1-gpl), 6,436 stars, last push 2026-11-28, C++, GPL-3.0 (not permissive). [rhasspy/piper](https://github.com/rhasspy/piper), 11,335 stars, archived, last push 2025-08-26, C++, MIT (permissive).
- Weights / data: no grant from the Piper project ([LICENSING.md](https://github.com/OHF-Voice/piper1-gpl/blob/master/docs/LICENSING.md)). `en_US-ljspeech-medium` MODEL_CARD: dataset public domain, trained from scratch ([card](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/ljspeech/medium/MODEL_CARD)). `en_US-lessac-medium`: Lessac Blizzard 2013, research-only as summarised by Piper, not permissive. espeak-ng GPL-3.0.
- CPU RTF: Pi 4 sherpa table, lessac-medium 0.349–0.812 across 4 to 1 threads; libritts_r-medium 0.357–0.790. Laptop RTF for this repo's binary: not measured in this pass. An in-repo table lists RTF 0.057 on 1 core for ljspeech-medium and does not name the CPU in the header I read, so that 0.057 is not used here.
- Mobile: official binaries include arm64 and armv7 Raspberry Pi builds ([CLI doc](https://github.com/OHF-Voice/piper1-gpl/blob/master/docs/CLI.md)). Snapdragon RTF: not measured.
- Controls: `length_scale`, `noise_scale`, `noise_w`, `sentence_silence`, `volume`, `[[phonemes]]`. No SSML. No emotion id.
- Plug-in: this is the current mouth. `MouthCue` pitch and energy stay post-render. Breath pauses are not inserted by the live server.
- Risk: GPL-3.0 if the new engine is linked into the product binary. The current design keeps Piper in another process. Lessac-derived voices are the wrong weights for a later product even if a private test is allowed.

### Kokoro-82M, kokoro-onnx, Kokoros

- Repos: [hexgrad/kokoro](https://github.com/hexgrad/kokoro), 10,433 stars, last push 2025-08-06, primary language JavaScript on GitHub, Apache-2.0. [thewh1teagle/kokoro-onnx](https://github.com/thewh1teagle/kokoro-onnx), 2,934 stars, last push 2026-09-01, Python, MIT. [lucasjinreal/Kokoros](https://github.com/lucasjinreal/Kokoros), 843 stars, last push 2026-10-05, Rust, Apache-2.0.
- Weights: Apache-2.0 (permissive). Training-audio notes include CC BY, as above. espeak-ng GPL-3.0 if that phonemizer is linked.
- CPU RTF: not measured on a laptop in the official README or EVAL page. Pi 4 sherpa: `kokoro-en-v0_19` RTF 2.774 (4 threads) to 6.629 (1 thread); `kokoro-multi-lang-v1_0` 3.191 to 7.635. Kokoros README claims "insanely fast" and a 1–2 s time-to-first-audio for its HTTP stream. Those are not an RTF.
- Mobile: HayaiTTS packages it for Android. No Snapdragon RTF found.
- Controls: `speed`, voice id, phoneme string (`/kˈOkəɹO/`), and in Kokoros a weighted style mix. No PAD vector. No SSML. No per-phoneme duration API in the README.
- Plug-in: `MouthCue.rate` → `speed`. A mood can pick or blend a voice tensor, which is a coarse style, not Samantha's six knobs. Waveform then source-filter. Output is audio, not BFCC.
- Risk: Pi 4 says it is not a phone-class real-time model at v1.0 size (about 311–330 MB in the sherpa table). Style mix can change identity, which fights a fixed persona.

### Pocket TTS

- Repo: [kyutai-labs/pocket-tts](https://github.com/kyutai-labs/pocket-tts). 10,432 stars. Last push 2026-11-27. Python. Paper link on the README is [arXiv:2509.06926](https://arxiv.org/abs/2509.06926) (Continuous Audio Language Models). The README also points at Kyutai blog posts dated January, September, and October 2026.
- Code license: the LICENSE file is the MIT permission text. Permissive.
- Weights: Hugging Face model `kyutai/pocket-tts` card field `license: cc-by-4.0`. Not MIT/Apache/BSD. Voice-file licenses are a different page, [kyutai/tts-voices](https://huggingface.co/kyutai/tts-voices), which this pass did not read line by line. The direct weight README returned HTTP 401; the license field came from the public model API.
- CPU speed, in the README's words: "Faster than real-time, ~6x real-time on a CPU of MacBook Air M4", "Uses only 2 CPU cores", "~200ms to get the first audio chunk". Same README, a 4-vCPU x86 VM: "RTF ~2.3-2.5x on CPU vs. ~6.28x on GPU". In that sentence a higher number is faster, so it is not academic RTF. Both quotes are faster than real time on the machines named.
- Mobile: a linked LiteRT port is described as about 1× real time on Android phone GPUs, not CPU. Phone CPU RTF: not measured here. Snapdragon: not named.
- Controls: voice prompt or a saved voice state, language id, including small English models down to 1.9M parameters. No pitch, energy, or emotion argument in the sections read. One catalog voice is an Expresso "confused" clip, which is a fixed voice, not a knob.
- Plug-in: poor fit for per-phoneme prosody. A breath pause can still be silence around the audio, and the source-filter can still tilt the waveform. Cloning a persona is a different product decision and is out of scope here.
- Risk: CC-BY-4.0 weights. Prompt cloning will not track `pitch_st` unless we measure that it happens to. PyTorch, not ONNX, in the main path. sherpa has a Pocket example; its Pi 4 RTF was not in the table I parsed.

### Supertonic 3

- Repo: [supertone-oss-archive/supertonic](https://github.com/supertone-oss-archive/supertonic). 13,763 stars. Last push 2026-09-09. Archived. Swift is the primary language on GitHub; examples include Rust.
- Code: MIT. Permissive.
- Weights: OpenRAIL-M. Not permissive. 99M parameters claimed on the README, 44.1 kHz.
- CPU RTF: "average RTF of 0.3×" on an Onyx Boox Go 6, convention not defined. Laptop RTF: not measured.
- Mobile: e-reader and a Raspberry Pi video. Snapdragon RTF: not measured. sherpa ships a Supertonic example.
- Controls: language id, fixed voice style, inline tags including breath, laugh, and sigh. No per-phoneme F0. Voice cloning is not in the open-weight path the README describes.
- Plug-in: expand `horbm-breath` inhale/exhale into `<breath>` and put `plan_pauses` in as silence or punctuation. Resample 44.1 kHz down to the 16 kHz or 24 kHz mouth. Then source-filter.
- Risk: archived, OpenRAIL-M, and an undefined RTF unit. Do not treat the star count as a maintenance promise.

### KittenTTS

- Repo: [KittenML/KittenTTS](https://github.com/KittenML/KittenTTS). 17,133 stars. Last push 2026-11-19. Python.
- Code: Apache-2.0. Permissive.
- Weights, split: [kitten-tts-2-pico](https://huggingface.co/KittenML/kitten-tts-2-pico) `license: apache-2.0` (permissive), and the card text says the models, voice packs, and bundled G2P files are Apache-2.0. [kitten-tts-2](https://huggingface.co/KittenML/kitten-tts-2) (1.7B) is `license: other`, `license_name: stellon-labs-community-license`. The license introduction allows research and non-commercial use, and free commercial use only under 1,000,000 USD annual revenue and 1,000,000 USD total funding. Not permissive.
- CPU RTF: not measured as a number. The README says the Pico model (about 4 MB int4, about 7M parameters) "generates speech faster than realtime on a single smartphone CPU thread" at 40–50 MB peak memory. The 1.7B model "runs real time on a CPU" with no factor.
- Mobile: that smartphone sentence is the evidence. The chip is not named. Snapdragon RTF: not measured.
- Controls: on the 1.7B path, a leading `[emotion]` tag, `<event>` tags, and `(((emphasis)))`, plus a decoding preset. The README calls emotion control beta. Pico's card, as read, is a small multilingual ONNX model, not that tag API.
- Plug-in: Pico is a CPU voice with almost no prosody API, so it loses to Matcha. The 1.7B tags could carry mood, and the Stellon license is acceptable for a private test and not a silent product choice.
- Risk: two licenses in one family. Using the expressive checkpoint under the Apache code license would be a mistake.

### MeloTTS

- Repo: [myshell-ai/MeloTTS](https://github.com/myshell-ai/MeloTTS). 7,734 stars. Last push 2024-12-24. Python. MIT code (permissive). The English Hugging Face README fetched here also has YAML `license: mit`, and the same file's `language` list says `ko`, so I am not treating that YAML as a clean English-only weights grant. Call the weights MIT only as that card states it, and re-read the English v2 card before product use.
- CPU RTF: README says "Fast enough for CPU real-time inference" and prints no number. sherpa Pi 4 `vits-melo-tts-zh_en`: RTF 2.518 (4 threads) to 6.727 (1 thread), slower than real time on that board.
- Mobile: Pi 4 evidence is the slow one. Snapdragon: not measured.
- Controls: a speed factor shows up in the sample URLs (`speed_1.0`). Speaker per language. No emotion embedding in the README.
- Plug-in: same as a VITS Piper, rate only, then source-filter. Based on VITS / Bert-VITS2, so the waveform is the plug, not a mel we should strip unless a fork exposes it.
- Risk: the "real-time" sentence and the Pi 4 table disagree if someone hears "real-time" as RTF under 1 on a small ARM CPU. It may still be real-time on a laptop. Not measured here.

### FastSpeech 2 (variance adaptor)

- Repo: [ming024/FastSpeech2](https://github.com/ming024/FastSpeech2). 2,202 stars. Last push 2023-10-27. Python. Code MIT (permissive). Paper [arXiv:2006.04558](https://arxiv.org/abs/2006.04558).
- Weights / data: no weight license line in the README. Datasets named: LJ Speech (public domain), AISHELL-3, LibriTTS. A checkpoint license was not stated.
- CPU RTF: not measured. The README's speed remark is training steps on a GTX 1080 Ti, not inference RTF.
- Mobile: not measured.
- Controls: the README says pitch, volume, and speaking rate can be set as ratios, and the example flags are `--duration_control 0.8` and `--energy_control 0.8`. Phoneme alignments come from Montreal Forced Aligner. Output shown is a mel spectrogram, then MelGAN or HiFi-GAN.
- Plug-in: this is the closest published control surface to `pitch_st`, `energy`, and `rate` per utterance, and the variance adaptor is the usual place for per-phoneme pitch, energy, and duration. Wiring our numbers means a fork of `synthesize.py`, which is more work than Matcha's CLI. Mel can feed a mel vocoder, not FARGAN.
- Risk: last commit 2023, LJSpeech quality, no CPU number. Right model to copy ideas from. Wrong first binary to drop in.

### StyleTTS 2

- Repo: [yl4579/StyleTTS2](https://github.com/yl4579/StyleTTS2). 6,387 stars. Last push 2024-08-10. Python. Paper [arXiv:2306.07691](https://arxiv.org/abs/2306.07691).
- Code: MIT. Permissive.
- Weights: not MIT. The README requires the listener to be told the speech is synthesized, unless the speaker licensed the voice. Inference "depends on a GPL-licensed package" (a fork is GPL; a separate PyPI package uses gruut and is described as MIT and lower quality).
- CPU RTF: not measured. The README mentions CPU inference only as a workaround for a GPU numerical-noise bug.
- Mobile: not measured.
- Controls: style diffusion, reference or sampled style, duration model. That is a style token, not SSML, not PAD.
- Plug-in: Kokoro is the CPU-shaped descendant (decoder only, no diffusion). Running StyleTTS 2 itself on the laptop is a quality ceiling check, not the real-time path.
- Risk: diffusion cost, GPL phonemizer fork, and the disclosure term. No CPU RTF.

### F5-TTS and E2 TTS

- F5 repo: [SWivid/F5-TTS](https://github.com/SWivid/F5-TTS). 15,676 stars. Last push 2026-11-26. Python. Code MIT (permissive). Weights [SWivid/F5-TTS](https://huggingface.co/SWivid/F5-TTS) `license: cc-by-nc-4.0`. Not permissive (non-commercial). Paper [arXiv:2410.06885](https://arxiv.org/abs/2410.06885).
- F5 speed: README benchmark is a single L20 GPU, 16 NFE. F5-TTS Base with Vocos: RTF 0.0394 (concurrency 2, client-server, average latency 253 ms), RTF 0.0402 (TensorRT-LLM offline), RTF 0.1467 (PyTorch offline). CPU RTF: not measured.
- E2: paper [arXiv:2406.18009](https://arxiv.org/abs/2406.18009), flow-matching mel, no duration model. No official repo at the URL I guessed. Community ports [eschmidbauer/e2-tts-pytorch](https://huggingface.co/eschmidbauer/e2-tts-pytorch) and [ResembleAI/e2-tts-pytorch-small](https://huggingface.co/ResembleAI/e2-tts-pytorch-small) both show `license: apache-2.0` on the model API. I did not read their READMEs. CPU RTF: not measured. Those Apache fields are the card metadata, not a claim that the paper's original weights are Apache.
- Controls: reference audio (zero-shot speaker), not phoneme pitch. Vocoders named for F5 are Vocos and BigVGAN, which take a mel.
- Plug-in: reference clip plus text. Our `pitch_st` has nowhere to go unless a fork adds it. Mel is not FARGAN features.
- Risk: F5's published speed is a data-center GPU. CC-BY-NC blocks a later product even though a private test is allowed. E2 has no CPU number.

### EmotiVoice

- Repo: [netease-youdao/EmotiVoice](https://github.com/netease-youdao/EmotiVoice). 8,544 stars. Last push 2026-09-03. Python. Code Apache-2.0 (permissive), from the repo LICENSE.
- Weights: no separate weight license found. The Apache file is the repository license. Do not assume the checkpoints are Apache until their card says so.
- CPU RTF: not measured. The quick start says the Docker image wants an NVIDIA GPU.
- Mobile: a Mac arm64 DMG is linked from the README (28 Dec 2023). No RTF.
- Controls: prompt-controlled emotion (happy, excited, sad, angry, and others), 2000 voices claimed, and a speed control added to the OpenAI-compatible API. Not per-phoneme.
- Plug-in: map PAD to a prompt word, keep pauses outside the model. Only after a CPU timing exists.
- Risk: GPU-first docs, weights license unclear, last meaningful product surface is a 2023 app.

### Parler-TTS Mini

- Repo: [huggingface/parler-tts](https://github.com/huggingface/parler-tts). 5,600 stars. Last push 2024-12-10. Python. Code Apache-2.0 (permissive).
- Weights: [parler-tts/parler-tts-mini-v1](https://huggingface.co/parler-tts/parler-tts-mini-v1) `license: apache-2.0` (permissive). The README calls Mini an 880M model and says datasets and weights are under a permissive license. I am treating the card field as the weights license.
- CPU RTF: not measured.
- Mobile: not measured.
- Controls: a natural-language description of gender, pitch, speaking rate, style, and reverberation. That can be generated from `MouthCue` as a sentence. It is not a numeric semitone, and it is not stable phoneme timing.
- Plug-in: a side string, like the persona prompt, not the Piper scales. 880M autoregressive codec TTS is unlikely to beat Matcha on a laptop. Not measured, so it stays off the first test.
- Risk: size and latency unknown on CPU. Description control can ignore the numbers we send.

### OuteTTS

- Repo: [edwko/OuteTTS](https://github.com/edwko/OuteTTS). 1,440 stars. Last push 2026-03-23. Python. GitHub license Apache-2.0 (permissive).
- Weights: [OuteAI/OuteTTS-1.0-0.6B](https://huggingface.co/OuteAI/OuteTTS-1.0-0.6B) `license: apache-2.0` (permissive). The card names training data Multilingual LibriSpeech (CC BY 4.0) and Common Voice (CC-0). There is also a 1B model named on the README.
- CPU RTF: not measured. The README's RTF chart is an NVIDIA L40S. llama.cpp is a supported backend, so a CPU run is possible. No token rate was printed in the text I read.
- Mobile: not measured.
- Controls: the README line found here says the model inherits the reference speaker's emotion, style, and accent. That is a prompt, not a slider.
- Plug-in: same class as NeuTTS, a small speech LM. Our scales do not go in. Pauses can wrap the audio.
- Risk: GPU chart only. 0.6B–1B on a laptop CPU is a different budget from an 18M flow model. Not measured.

### NeuTTS, including NeuTTS-2E

- Repo: [neuphonic/neutts](https://github.com/neuphonic/neutts). 6,348 stars. Last push 2026-07-30. Python. GitHub license field `NOASSERTION`.
- Weights, from the README table, not from the HF files (those returned HTTP 401): NeuTTS-Air Apache-2.0 (permissive). NeuTTS-Nano and NeuTTS-2E "NeuTTS Open License 1.0" (not permissive). The README says that license is free research and limited commercial use, with a paid license for large-revenue deployments. I did not open the license body beyond that README.
- CPU numbers: not an RTF. llama-bench, Q4_0, speech LM only, codec excluded. Galaxy A25 5G CPU: Air 20 tokens/s, Nano 45 tokens/s. Ryzen 9 HX 370: 119 and 221. iMac M4 16 GB: 111 and 195. The README says the codec is 50 Hz and that these benches are not the full pipeline. I am not converting tokens/s into an RTF.
- NeuTTS-2E: about 125M active parameters, text in, 4 fixed speakers, 6 emotions plus neutral, GGUF Q4 and Q8. Cloning is off for 2E. Streaming is GGUF only. 2E was not in the token table.
- Mobile: the Galaxy A25 row is a phone CPU for the LM only. Snapdragon is not named. Full audio RTF: not measured.
- Controls: 2E has discrete emotions. Air and Nano clone from about 3 seconds and do not list emotions.
- Plug-in: 2E's emotion label can carry a coarse mood. It cannot take `pitch_st` or a phoneme duration. llama.cpp / GGUF is a GGML-family runtime. This repo's locks keep that class out of the product binary. A private out-of-process test is still allowed by the research rules.
- Risk: no full-pipeline RTF, a non-permissive license on the emotion model, and a codec that the benchmark left out.

### Silero

- Repo: [snakers4/silero-models](https://github.com/snakers4/silero-models). 6,236 stars. Last push 2026-10-15. The repo LICENSE file begins "Attribution-NonCommercial-ShareAlike 4.0 International". The README badge says "CC BY-NC 4.0". Both are not permissive. They disagree with each other (share-alike vs not). Code and weights were not given separate grants in the files I opened.
- CPU RTF: not measured in this pass. SSML is documented for v3, v4, and v5 via the wiki link in the README. I did not open the wiki, so I will not list the tags.
- Mobile: not measured here.
- Plug-in: if the wiki SSML has `prosody`, it could take rate, pitch, and break. That is unverified here. Non-commercial terms rule it out of a later product and allow a private test.
- Risk: the two license texts. Do not pick one and ignore the other.

### seslen-tts (small, Turkish, the control surface to copy)

- Repo: [seslen-tr/seslen-tts](https://github.com/seslen-tr/seslen-tts). 1 star. Last push 2026-11-21. Python. Code MIT (permissive), LICENSE file.
- Weights: model card `license: cc-by-sa-4.0`. Not permissive (share-alike). The card text says weights and voices are CC BY-SA 4.0, the teacher VoxCPM2 is Apache-2.0, StyleTTS 2 is MIT, and YODAS2 Turkish slices are CC BY 3.0.
- CPU RTF: the README says "Real-time factor ≈ 0.2–0.4 on a laptop CPU". One machine class, no CPU model string. ONNX Runtime, about 330 MB, no PyTorch.
- Mobile: not measured.
- Controls: 16 voices, 9 emotions (neutral, joyful, excited, warning, curiosity, apology, sad, angry, whisper), lexical stress, question intonation, paragraph pitch fall, comma and period pauses. Style vectors in `stiller.npz`.
- Plug-in: not our English lane. It is the smallest working example of emotion id plus intonation plus pauses on ONNX. The English engine we test should grow toward that surface, not toward a Turkish model swap.
- Risk: author RTF with no CPU name, CC-BY-SA weights, language mismatch.

### vox-tts (0 stars, Rust, two speeds)

- Repo: [Zertrox123/vox-tts](https://github.com/Zertrox123/vox-tts). 0 stars. Last push 2026-11-20. Rust. Code MIT (permissive).
- Weights: not in the repo. README: Chatterbox MIT, Kokoro-82M Apache-2.0, ONNX Runtime MIT, espeak-ng GPL-3.0 optional, Piper voices per their own cards.
- CPU speed, author's words: expressive engine "roughly 0.3–0.5× real time on an Apple-silicon laptop" (slower than real time). Lite personas "5–13× real time". Model load about 20 s. No academic RTF table.
- Controls: emotion intensity, an emotional voice prompt, SSML-like `<prosody rate pitch volume>`, `<ipa>`, and on the lite path TD-PSOLA plus LPC whisper/breath. That lite DSP is a cousin of our source-filter, not a reason to replace it.
- Plug-in: the lite path is Piper or Kokoro plus post pitch. We already do post pitch. The expressive path misses the real-time bar by the author's own number.
- Risk: 0 stars, Chatterbox-class model, slower than real time for the part that actually has emotion.

### emotional-tts-mobilint-npu (0 stars)

- Repo: [vrushabh05/emotional-tts-mobilint-npu](https://github.com/vrushabh05/emotional-tts-mobilint-npu). 0 stars. Last push 2026-11-06. Python. GitHub license field empty. License: unknown.
- Weights / data: Tacotron 2 plus HiFi-GAN, RAVDESS named (1,440 clips, 8 emotions). RAVDESS terms were not opened.
- CPU RTF: 0.1312 for the HiFi-GAN generator. NPU RTF 0.0354. The README says the emotion input was baked to neutral for the NPU graph, and the per-emotion RTF file reuses one mel, so those rows are not emotion-conditioned. Tacotron stays on CPU or GPU. Tacotron RTF: not measured.
- Mobile: NPU, not a phone CPU. Snapdragon: not this chip.
- Plug-in: none. It is a vocoder bake-off that removed the emotion at compile time. It does not replace FARGAN.
- Risk: unknown license, mode-collapse note, emotion not live on the fast path.

### GTR-Voice

- Repo: [ZehuaKcrissLi/GTR-Voice](https://github.com/ZehuaKcrissLi/GTR-Voice). 16 stars. Last push 2026-11-08. License field empty. License: unknown. Paper [arXiv:2406.10514](https://arxiv.org/abs/2406.10514).
- CPU RTF: not measured.
- Controls: glottalization, tenseness, and resonance, on a Mandarin FastPitch and on a frozen StyleTTS with a GTR embedder. That is the research cousin of our open quotient and tilt, not a drop-in English engine.
- Plug-in: do not swap the mouth for it. If a later test wants articulatory labels, this paper is the prior art. The source-filter we have already renders tension, breathiness, openness, and nasality on Piper PCM.
- Risk: unknown license, no CPU number, Mandarin FastPitch path, original checkpoints not all shipped (the README says so).

### EmoTra-TTS

- Repo: [Liu-Tianchi/EmoTra-TTS](https://github.com/Liu-Tianchi/EmoTra-TTS). 100 stars. Last push 2026-08-26. GitHub license `NOASSERTION`.
- Weights: fine-tune of CosyVoice 2. CosyVoice's license was not opened in this pass. Unknown for product purposes.
- CPU RTF: not measured. The design is an LLM plus flow matching.
- Controls: start and end valence-arousal-dominance, five interpolated tokens, `--emo_scale`. That is the closest research API to our PAD. It is not a CPU engine.
- Plug-in: a private GPU experiment at most. Not the laptop test.
- Risk: no CPU number, unclear weight license, CosyVoice-sized model.

### piper-plus and piper-rs

- [ayutaz/piper-plus](https://github.com/ayutaz/piper-plus). 245 stars. Last push 2026-11-21. MIT code (permissive). Description: multilingual VITS with C++, C#, Rust, Go, Python, and WASM bindings. CPU RTF: not measured here. Weights: not read. Same Piper-family limits until a model card is opened.
- [thewh1teagle/piper-rs](https://github.com/thewh1teagle/piper-rs). 67 stars. Last push 2026-05-21. Rust. GitHub license field empty. License: unknown. It loads Piper models. It does not add emotion. Weights follow the Piper card of whatever file you pass.

### What I looked up and am not ranking

StyleTTS 2 CPU ports with a measured laptop RTF: not found in this pass. A burn TTS engine: not found. candle ports that showed up (fish-speech.rs, qwen3-tts-rs, vibevoice-rs) are speech-LM or GPU-shaped and had no CPU RTF in the search snippets, so they are not candidates. OuteTTS, Parler, F5, E2, EmotiVoice, and NeuTTS-2E stay in the catalogue above because the question asked for them, and they lose the first test on missing CPU RTF or on a non-permissive weight license or both.

## Ranked for a laptop CPU test

1. Matcha-TTS English ONNX in sherpa-onnx. First test. Pi 4 RTF under 1, paper MOS above VITS on a GPU, MIT code, Apache-2.0 ONNX card, rate and temperature and steps.
2. Kokoro-82M ONNX. Second test. Measure RTF on the laptop before calling it real-time. Apache-2.0 weights, style blend, Pi 4 RTF over 1.
3. Pocket TTS. Fastest published laptop quote. CC-BY-4.0 weights. Weak numeric prosody.
4. Supertonic 3. Breath tags. OpenRAIL-M. Archived. RTF unit unclear.
5. Piper ljspeech, the control to beat, not the new engine.

The single best one to run first is Matcha, pack `matcha-icefall-en_US-ljspeech`, same sentences as Piper `en_US-ljspeech-medium`, one thread and four threads, academic RTF, then a listen for speaking rate 0.9 and 1.1. If that RTF is under 1 and the voice is too flat, Kokoro is the next binary, and the first thing written down is its RTF on this CPU.

## Sources

- [shivammehta25/Matcha-TTS](https://github.com/shivammehta25/Matcha-TTS) and [arXiv:2309.03199](https://arxiv.org/abs/2309.03199)
- [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) and the [Pi 4 RTF table](https://k2-fsa.github.io/sherpa/onnx/tts/pretrained_models/rtf.html)
- [matcha-icefall-en_US-ljspeech card](https://huggingface.co/csukuangfj/matcha-icefall-en_US-ljspeech)
- [LJ Speech](https://keithito.com/LJ-Speech-Dataset/)
- [OHF-Voice/piper1-gpl](https://github.com/OHF-Voice/piper1-gpl), [voice licensing](https://github.com/OHF-Voice/piper1-gpl/blob/master/docs/LICENSING.md), [ljspeech MODEL_CARD](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/ljspeech/medium/MODEL_CARD), [rhasspy/piper](https://github.com/rhasspy/piper) `src/cpp/piper.cpp` scale defaults
- [hexgrad/kokoro](https://github.com/hexgrad/kokoro), [Kokoro-82M card](https://huggingface.co/hexgrad/Kokoro-82M), [kokoro-onnx](https://github.com/thewh1teagle/kokoro-onnx), [Kokoros](https://github.com/lucasjinreal/Kokoros)
- [kyutai-labs/pocket-tts](https://github.com/kyutai-labs/pocket-tts), model API license field `cc-by-4.0` on `kyutai/pocket-tts`, [arXiv:2509.06926](https://arxiv.org/abs/2509.06926)
- [supertone-oss-archive/supertonic](https://github.com/supertone-oss-archive/supertonic), [supertonic-3 card](https://huggingface.co/supertone-oss-archive/supertonic-3)
- [KittenML/KittenTTS](https://github.com/KittenML/KittenTTS), [pico card](https://huggingface.co/KittenML/kitten-tts-2-pico), [kitten-tts-2 card and Stellon license](https://huggingface.co/KittenML/kitten-tts-2)
- [myshell-ai/MeloTTS](https://github.com/myshell-ai/MeloTTS)
- [ming024/FastSpeech2](https://github.com/ming024/FastSpeech2), [arXiv:2006.04558](https://arxiv.org/abs/2006.04558)
- [yl4579/StyleTTS2](https://github.com/yl4579/StyleTTS2), [arXiv:2306.07691](https://arxiv.org/abs/2306.07691)
- [SWivid/F5-TTS](https://github.com/SWivid/F5-TTS), [arXiv:2410.06885](https://arxiv.org/abs/2410.06885), [arXiv:2406.18009](https://arxiv.org/abs/2406.18009) (E2 TTS)
- [netease-youdao/EmotiVoice](https://github.com/netease-youdao/EmotiVoice)
- [huggingface/parler-tts](https://github.com/huggingface/parler-tts), [parler-tts-mini-v1](https://huggingface.co/parler-tts/parler-tts-mini-v1)
- [edwko/OuteTTS](https://github.com/edwko/OuteTTS), [OuteTTS-1.0-0.6B](https://huggingface.co/OuteAI/OuteTTS-1.0-0.6B)
- [neuphonic/neutts](https://github.com/neuphonic/neutts)
- [snakers4/silero-models](https://github.com/snakers4/silero-models)
- [seslen-tr/seslen-tts](https://github.com/seslen-tr/seslen-tts)
- [Zertrox123/vox-tts](https://github.com/Zertrox123/vox-tts)
- [vrushabh05/emotional-tts-mobilint-npu](https://github.com/vrushabh05/emotional-tts-mobilint-npu)
- [ZehuaKcrissLi/GTR-Voice](https://github.com/ZehuaKcrissLi/GTR-Voice), [arXiv:2406.10514](https://arxiv.org/abs/2406.10514)
- [Liu-Tianchi/EmoTra-TTS](https://github.com/Liu-Tianchi/EmoTra-TTS)
- [ayutaz/piper-plus](https://github.com/ayutaz/piper-plus), [thewh1teagle/piper-rs](https://github.com/thewh1teagle/piper-rs)
- [HayaiTTS](https://github.com/HayaiApp/HayaiTTS)
- [FARGAN, arXiv:2405.21069](https://arxiv.org/abs/2405.21069), [xiph/LPCNet](https://github.com/xiph/LPCNet)
- This repo: `voice-stack/local-server/src/mouth.rs`, `horbm/crates/horbm-voice/src/moment_voice.rs`, `horbm/crates/horbm-breath`, `crates/galion-source-filter`, `voice-stack/emotion-in/src/synth.rs`, `crates/galion-cascade/src/lib.rs`, `galion-emotion/src/express.rs`
