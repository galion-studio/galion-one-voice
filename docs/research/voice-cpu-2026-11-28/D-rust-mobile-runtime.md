# D — Rust CPU and mobile runtime for an expressive voice

Date: 2026-11-28. Research only. No product code. No licence file in this repo was edited.

Any licence is fine for this research and for a private laptop proof. The marks below are so a later product decision can see the difference. **Permissive** here means MIT, Apache-2.0, BSD-3-clause, ISC, CC0, or public domain. **Restrictive** means GPL, AGPL, CC BY-NC, or a non-commercial / research-only term. CC BY is attribution, not permissive. CC BY-SA is share-alike; Piper's own commercial-use page says whether that reaches a trained model is unsettled, so it is marked restrictive until someone decides. **Not stated** means the page that was opened does not give a licence.

Star counts and last-push dates are GitHub API values read on 2026-11-28. A speed figure is copied from the linked page. Where no page gives a number, the cell says **not measured**.

## Recommendations

### 1. Speech engine for the first CPU proof: Piper `en_US-ljspeech-medium` behind the official sherpa-onnx Rust API

**Why.** It is the voice this tree already pins, at 22050 Hz, and published CPU numbers put it faster than real time on the machines that have been measured. On a Raspberry Pi 4, sherpa's Piper voices sit at RTF 0.35–0.81 (compute / audio) from 4 threads down to 1 thread. On an i9-13900K, `en_US-ljspeech-medium` is RTF 0.058 at 1 thread and 0.021 at 4. The official Rust API is `OfflineTts` in [k2-fsa/sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) (Apache-2.0, permissive). Keep that process out of the root workspace, the same way `galion-piper-rt` already keeps `ort` out.

**Code.** sherpa-onnx Apache-2.0 (permissive). ONNX Runtime MIT (permissive), from the project README. Phonemiser [espeak-ng](https://github.com/espeak-ng/espeak-ng) is GPL-3.0 (restrictive): `COPYING` is the GPL-3 text and GitHub reports GPL-3.0. The current Piper tree [OHF-Voice/piper1-gpl](https://github.com/OHF-Voice/piper1-gpl) is also GPL-3.0 (restrictive). The older [rhasspy/piper](https://github.com/rhasspy/piper) `LICENSE.md` is MIT (permissive). A private laptop proof may link the GPL phonemiser. A product build has to decide whether espeak-ng stays a separate process.

**Weights / data.** The model card for `en_US-ljspeech-medium` says the dataset is LJSpeech and the dataset licence is public domain. Piper's commercial-use page lists that voice under "trained from scratch" with dataset licence public domain, and says the Piper project grants no licence of its own over voice models. ([MODEL_CARD](https://huggingface.co/rhasspy/piper-voices/blob/main/en/en_US/ljspeech/medium/MODEL_CARD), [COMMERCIAL_USE.md](https://github.com/OHF-Voice/piper1-gpl/blob/main/docs/COMMERCIAL_USE.md), [issue 355](https://github.com/OHF-Voice/piper1-gpl/issues/355)) Dataset: public domain (permissive). Weight-file grant from Piper: none stated.

**Other options considered.** Kokoro-82M is the quality step, not this first proof: it misses real time on a Pi 4 (RTF 2.8–6.6) and on a 2-core Neoverse-N1 (audio/compute ×0.87). Partii's burn port is 0 stars, three days old, and the chip in its RTF table is not named. `piper-rs` wraps the same ONNX and adds a second `ort`. Candle Qwen / CosyVoice and IndexTTS2 have no CPU RTF in the pages read here. Python `piper-tts` 1.8.0 is the same model without a Rust host, and that package is the GPL tree.

### 2. Laptop quality step, only after the Piper proof: Kokoro-82M at 24 kHz

**Why.** The output rate is already 24000 Hz, so the 24 kHz loop needs no resample. The weight card is Apache-2.0. On an i9-13900K, fp32 ONNX is RTF 0.517 at 1 thread and 0.172 at 4. On a 4-core Xeon Platinum 8272CL, ONNX mean RTF is 0.641. It is faster than real time on those two laptop-class CPUs, and it is not on a Pi 4 or a 2-core N1. Do not put it on a phone on the strength of the laptop numbers. No Snapdragon and no Apple RTF was found.

**Code.** [hexgrad/kokoro](https://github.com/hexgrad/kokoro) Apache-2.0 (permissive). [Kokoros](https://github.com/lucasjinreal/Kokoros) Apache-2.0 (permissive). sherpa-onnx Apache-2.0. espeak-ng GPL-3.0 (restrictive) when that G2P is linked. Crane, the author's newer engine, is MIT code; its speed is not measured here.

**Weights / data.** [Kokoro-82M card](https://huggingface.co/hexgrad/Kokoro-82M/raw/main/README.md) `license: apache-2.0` (permissive). The card names `yl4579/StyleTTS2-LJSpeech` as `base_model`. The training-corpus licence beyond that field was not read. Not stated.

**Other options considered.** Matcha LJSpeech plus Vocos in sherpa is 22050 Hz and RTF 0.41–0.94 on a Pi 4, one speaker, so it is the small-ARM quality option if Kokoro does not fit. Piper `en_US-ljspeech-high` on the same i9 is RTF 0.425 at 1 thread, much slower than medium. Pocket TTS and Supertonic appear in a vendor CPU bench and are not Rust; their licences were not re-read from the model cards, so they are not picks.

### 3. Vocoder: call FARGAN in C. Do not rewrite it

**Why.** FARGAN is the vocoder already chosen: 20 features every 10 ms, 16 kHz, 600 MFLOPS, BSD-style `COPYING`. The C entry point `fargan_synthesize_int` already exists. No Rust crate found on 2026-11-28 exports that call. The pure-Rust Opus ports either wrap `opus_decode` or reimplement the codec, and [ropus](https://github.com/0x4D44/ropus) says FARGAN PCM reconstruction is deferred. `restsend/opus-rs` carries an "LLM GENERATED" badge.

**Code.** [xiph/opus](https://github.com/xiph/opus) `COPYING` is the three-clause BSD text plus a royalty-free patent-licence note (permissive BSD; GitHub reports `NOASSERTION` because of the extra paragraph).

**Weights / data.** The FARGAN blobs ship in that same tree (`dnn/`). No separate weight licence was found, so they follow `COPYING` (permissive BSD) until a second file turns up. The training-set licence is not stated in the paper pages read here. Not stated.

**Other options considered.** Vocos, FreeV, APNet, iSTFTNet, and HiFi-GAN v3 are faster or similar on the CPUs in their papers and they are the wrong input: mel or magnitude/phase, not 20 Bark features. LPCNet is the phone-class duty table (Cortex-A72 / A53 / Neoverse N1) and Valin marked it superseded. WaveRNN in the Autovocoder bench is slower than real time (xRT 0.47). Mimi is 24 kHz and causal, and `galion-mimi` has no weights.

### 4. Resampler: rubato, ratio 2:3, no bandwidth extension in the first test

**Why.** 16000 × 3 / 2 = 24000, and 1280 samples (eight FARGAN frames, one 80 ms tick) become 1920. [rubato](https://github.com/HEnquist/rubato) 5.1 is MIT OR Apache-2.0 (permissive). It has no weights.

**Other options considered.** The linear interpolator in `mouth.rs` hits the sample count and images. speexdsp-rs, hasenbanck/resampler, and fast-audio-resampler are real crates; none has a published 16→24 timing. A neural bandwidth extender has no CPU RTF in the pages read here. Not measured. The first test stores band-limited 16 kHz audio in the 24 kHz buffer and listens.

### 5. First laptop test

Build `fargan_demo` from xiph/opus. Run `-features` then `-fargan-synthesis` on a real 16 kHz recording, one core, model already loaded. Write audio duration, wall time, and RTF. Then resample with rubato and check that 1280 samples become 1920. That is analysis-synthesis, not a text-to-speech voice. Text comes later, and only from a model that emits the 20 features. That model was not found.

## Licence table

| Candidate | Code licence | Mark | Weights / data licence | Mark |
|---|---|---|---|---|
| k2-fsa/sherpa-onnx | Apache-2.0 | permissive | none of its own; see the model it loads | — |
| microsoft/onnxruntime | MIT, stated on the project page | permissive | none | — |
| espeak-ng | GPL-3.0 (`COPYING` is GPL-3; GitHub SPDX GPL-3.0) | restrictive | language data ships in the same GPL tree | restrictive |
| rhasspy/piper | MIT (`LICENSE.md`) | permissive | see the voice card; project grants no model licence | — |
| OHF-Voice/piper1-gpl | GPL-3.0 | restrictive | same voice cards | — |
| en_US-ljspeech-medium | — | — | dataset public domain (MODEL_CARD and COMMERCIAL_USE.md). Piper grants no weight licence | permissive dataset; weight grant not stated |
| en_US-ljspeech-high | — | — | public domain on the same page | permissive dataset |
| en_US-hifi_tts_92-medium (Partii's voice) | — | — | CC BY 4.0 (COMMERCIAL_USE.md and Partii README) | attribution, not permissive |
| hexgrad/kokoro and Kokoro-82M | Apache-2.0 | permissive | card `license: apache-2.0`. Training corpus beyond `base_model` not read | permissive weights; corpus not stated |
| Kokoros | Apache-2.0 | permissive | the Kokoro ONNX above | permissive weights |
| Crane | MIT | permissive | not stated | not stated |
| thewh1teagle/piper-rs | MIT | permissive | Piper voice it loads | see that voice |
| thewh1teagle/sherpa-rs | MIT, archived | permissive | none | — |
| PartiiGames/text-to-speech | README MIT OR Apache-2.0; GitHub API Apache-2.0 | permissive | Hi-Fi TTS reader 92, CC BY 4.0 | attribution |
| madushan1000/piper_rs | AGPL-3.0 | restrictive | Piper voice it loads | see that voice |
| pykeio/ort | Apache-2.0 | permissive | none | — |
| huggingface/candle | Apache-2.0 | permissive | none | — |
| tracel-ai/burn | Apache-2.0 | permissive | none | — |
| SpenserCai/tts-rs | MIT | permissive | Qwen / CosyVoice weights not read | not stated |
| jpreprocess/jbonsai | BSD-3-clause | permissive | HTS voice data not read | not stated |
| vivym/piper-sdk-rs | MIT | permissive | not stated | not stated |
| WrldEngine/piper-tts-rs | GPL-3.0 | restrictive | not stated | not stated |
| gyroing/piper-rs | MIT | permissive | not stated | not stated |
| bcdeosce/BCDE-piper-vozz-rs | MIT | permissive | not stated | not stated |
| mdenil/kokoro-rust | Apache-2.0 | permissive | Kokoro weights | permissive if that card |
| RohanAwhad/kokoro-rust | none on the API | not stated | not stated | not stated |
| seba9989/Kokoro-Rust-PL | none on the API | not stated | not stated | not stated |
| danielclough/vibevoice-rs | MIT | permissive | not stated | not stated |
| DevMan57/indextts2-rust | none on the API | not stated | not stated | not stated |
| TrevorS/qwen3-tts-rs | none on the API | not stated | not stated | not stated |
| xiph/opus FARGAN | BSD-3-clause text in `COPYING` | permissive | in-tree `dnn/` blobs, no second licence found | permissive, corpus not stated |
| xiph/LPCNet | BSD-3-clause | permissive | in-tree weights, no second licence found | permissive, corpus not stated |
| gemelo-ai/vocos | MIT | permissive | card repeats "code is MIT"; no separate weight line. README names LibriTTS for `vocos-mel-24khz` | weight licence not stated |
| jik876/hifi-gan | MIT | permissive | torchaudio says the V3 LJSpeech weights were converted from the paper's models under MIT. Dataset LJSpeech is public domain on the Piper card | permissive code; weight line is torchaudio's, dataset public domain |
| kan-bayashi/ParallelWaveGAN | MIT | permissive | checkpoints not given a separate licence in the pages read | not stated |
| rishikksh20/iSTFTNet-pytorch | Apache-2.0 | permissive | not stated | not stated |
| vtuber-plan/iSTFTNet | MIT | permissive | not stated | not stated |
| YangAi520/APNet | none on the API | not stated | not stated | not stated |
| BakerBunker/FreeV | MIT | permissive | not stated | not stated |
| fatchord/WaveRNN | MIT | permissive | not stated | not stated |
| hubertsiuzdak/snac | MIT | permissive | not stated | not stated |
| kyutai-labs/moshi (Mimi) | Apache-2.0 | permissive | weight card not opened | not stated |
| HEnquist/rubato | MIT OR Apache-2.0 | permissive | none | — |
| hasenbanck/resampler | Apache-2.0 | permissive | none | — |
| rust-av/speexdsp-rs | MIT | permissive | none. Upstream Speex DSP was not re-read | code permissive |
| RustedBytes/fast-audio-resampler | MIT | permissive | none | — |
| decibri/decibri-resampler | Apache-2.0 | permissive | none | — |
| rishikksh20/mb-istftnet-pytorch | MIT | permissive | not stated | not stated |
| SpaceManiac/opus-rs | MIT OR Apache-2.0 | permissive | none (links libopus) | — |
| Lakelezz/audiopus | ISC | permissive, not MIT/Apache/BSD | none | — |
| restsend/opus-rs | `NOASSERTION` | not stated | not stated | not stated |
| 0x4D44/ropus | `NOASSERTION`; README says follow upstream once fetched | not stated until `COPYING` is applied | not stated | not stated |
| dignifiedquire/opurs | `NOASSERTION` | not stated | not stated | not stated |
| chastabor/opus-wave | `NOASSERTION` | not stated | not stated | not stated |
| 8b-is/mousiki | MIT | permissive | not stated | not stated |

Non-Rust runtimes that showed up with numbers, and are not the pick: Python Piper and Python Kokoro (the VoxRT and obole-ia benches), C `fargan_demo` and C LPCNet (the vocoder benches), PyTorch Vocos / HiFi-GAN / iSTFTNet / APNet / FreeV / WaveRNN (the paper benches). Their code and weight marks are the rows above. The first vocoder timing should be the C demo, not a new Rust port.

Two conventions show up in the sources. They are reciprocals. This note names which one a number uses.

- **RTF** = compute time / audio duration. Below 1 is faster than real time. Sherpa, APNet, FreeV, and the VoxRT blog use this.
- **xRT** = audio duration / compute time. Above 1 is faster than real time. The Vocos paper and the Autovocoder paper use this.
- **Duty** = fraction of one core used while synthesis keeps up with the clock. The Opus 1.5 page and the LPCNet shoestring paper use this.

## Ten lines on the path we already have

1. The speaker clock is `galion-heartbeat`: 24 kHz, 80 ms, 1920 mono samples, and the lock's 60 ms p95 budget (`crates/galion-heartbeat/src/lib.rs`, `LOCKS.toml` `[clock]`).
2. `samantha-local` on loopback serves that clock: `SPEAKER_RATE` is 24000 and one slice is 1920 samples; the mic/Vosk side is 16 kHz and 20 ms (`voice-stack/local-server/src/audio.rs`).
3. `GALION_MOUTH=native` on that server is a text mouth and returns no samples; the duplex `NativeMouth` is a different type and pulls a tone from `horbm_voice::FakeMouth` (`voice-stack/local-server/src/mouth.rs`, `horbm/crates/horbm-duplex/src/mouth.rs`).
4. Real speech is Piper `en_US-ljspeech-medium` at 22050 Hz, out of process, then a linear resample to 24 kHz; the runtime is `runtimes/galion-piper-rt` on `ort` 2.0.0-rc.15 and is excluded from the root workspace so `ort` stays out of it (`Cargo.toml`, `voice-stack/local-server/src/mouth.rs`).
5. `galion-ml-voice` (feature `speech`) tries the clone child (raw 24 kHz s16le), then that Piper worker, then `dlopen` of distro `libflite`, which is 16 kHz and resampled to 24 kHz (`crates/galion-ml-voice/src/speech/mod.rs`).
6. `galion-source-filter` shapes Piper or flite PCM per 80 ms frame with `biquad` 0.6 (tilt, two formants, two nasal zeros, exhale noise) and does not touch clone PCM (`crates/galion-source-filter`).
7. `horbm-breath` ticks lungs, pauses, and glottal/nasal/mouth controls on the same 80 ms clock; its inhale buffer is 16 kHz and 1280 samples, which is not the speaker rate (`horbm/crates/horbm-breath/src/lib.rs`).
8. `galion-emotion-in` reads a 24 kHz frame into a PAD target for the brain; it does not synthesise (`voice-stack/emotion-in/README.md`).
9. `galion-cascade` is the English Asr → Llm → Tts lane; the phone path takes 16 kHz in and writes 24 kHz out, and the default backends are stubs (`crates/galion-cascade/src/lib.rs`).
10. `horbm` / `horbm-brain` pick a clause and a mood; they emit no waveform. Crates already on this path include `galion-heartbeat`, `galion-source-filter`, `biquad`, `horbm-breath`, `galion-emotion-core`, `galion-tts-piper`, `galion-piper-rt` (`ort`), `galion-ml-voice`, `galion-cascade`, `galion-asr-vosk`, `horbm`, `horbm-brain`, `galion-tensor`. There is no FARGAN, no `rubato`, and no sherpa. `galion-mimi` is a stub with no weights.

## What FARGAN actually is

FARGAN is a vocoder, not a text-to-speech model. It turns 20 acoustic features, once every 10 ms, into 16 kHz speech. The 20 numbers are 18 Bark cepstra, a pitch period, and a voicing flag, the same feature set as LPCNet. Each 10 ms frame is four subframes of 40 samples (2.5 ms). The model is about 820k parameters and 600 MFLOPS, which is 0.6 GFLOPS. The paper reports higher quality than LPCNet and Framewise WaveGAN, and quality comparable to CARGAN and HiFi-GAN v1 at more than 50 times less compute. ([Valin, Mustafa, Büthe, arXiv:2405.21069](https://arxiv.org/html/2405.21069v2))

The Opus 1.5 page says that 600 MFLOPS is one fifth of the LPCNet they had been using, and that it "run[s] with less than 1% of a CPU core on laptops or even recent phones." That sentence is a duty figure for the vocoder inside Opus, not a measured text-to-speech real-time factor on a named Snapdragon, Apple, or AVX2 chip. ([Opus 1.5 Released](https://www.opus-codec.org/demo/opus-1.5/))

Jean-Marc Valin: FARGAN replaces LPCNet for most uses, the C code and the PyTorch training code live in the Opus tree, and in Opus the FARGAN signal replaces SILK packet-loss concealment rather than enhancing it. FARGAN can also synthesise from uncoded features. The 1.6 kb/s LPCNet quantiser was not ported onto it. ([xiph/LPCNet issue 215](https://github.com/xiph/LPCNet/issues/215))

The C entry points are `fargan_init`, `fargan_load_model`, `fargan_cont`, `fargan_synthesize` (float), and `fargan_synthesize_int` (int16). The demo reads `NB_FEATURES` floats and writes one LPCNet frame of PCM per call. ([dnn/fargan.h](https://gitlab.xiph.org/xiph/opus/-/blob/main/dnn/fargan.h), [dnn/fargan_demo.c](https://github.com/xiph/opus/blob/3da9f7a6/dnn/fargan_demo.c), [dnn/torch/fargan/README.md](https://github.com/xiph/opus/blob/main/dnn/torch/fargan/README.md))

The listening demo labels the proposed model "FARGAN 600MFLOPS" against HiFi-GAN v1 at 38.5 GFLOPS, CARGAN at 64.47 GFLOPS, Framewise WaveGAN at 1.2 GFLOPS, LPCNet at 2.8 GFLOPS, and HiFi-GAN v3 at 2.8 GFLOPS. Those are complexity labels on that page, not wall-clock RTFs. ([FARGAN Vocoder Demo](https://ahmed-fau.github.io/fargan_demo/))

`xiph/opus` `COPYING` is the three-clause BSD text, plus a note that Opus is under the royalty-free patent licences listed there. GitHub's API reports the licence as `NOASSERTION` because of that extra paragraph. Stars 3397, last push 2026-11-27, language C. ([github.com/xiph/opus](https://github.com/xiph/opus), [COPYING](https://github.com/xiph/opus/blob/main/COPYING))

### The plug-in gap

Piper, Kokoro, Matcha, VITS, HiFi-GAN, Vocos, iSTFTNet, APNet, and FreeV consume or emit mel spectra or a waveform. FARGAN consumes Bark cepstra plus pitch plus voicing. Nothing in this repository predicts those 20 floats. A Rust TTS crate that returns PCM cannot be pointed at `fargan_synthesize` without a new acoustic model, or without an analysis front-end that only copies an existing recording.

Eight FARGAN frames are exactly one heartbeat: 8 × 160 samples at 16 kHz = 1280 samples = 80 ms, and 1280 × 24000/16000 = 1920 samples. The rates divide. That arithmetic is why the resampler below is a 2:3 ratio and not a general arbitrary-rate problem. The missing piece is the model that fills the 8 × 20 feature matrix from text and from `horbm-breath`'s open quotient, breathiness, nasal coupling, and mouth openness.

`horbm-breath`'s inhale buffer is already 16 kHz. The speaker loop is 24 kHz. FARGAN sits on the 16 kHz side. The resampler sits between them.

## 1. Rust TTS and voice projects

### Engines that can speak on a CPU today

| Project | Stars | Last push | Licence | Language | CPU / mobile speed | How it would plug in |
|---|---:|---|---|---|---|---|
| [k2-fsa/sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) | 16295 | 2026-11-28 | Apache-2.0 | C++ with an official Rust API | Pi 4, RTF, lower is faster. Piper `en_US-glados` 0.812 / 0.480 / 0.391 / 0.349 at 1–4 threads. Piper `en_US-lessac-medium` 0.774–0.357. Matcha LJSpeech 0.941–0.411. Kokoro en v0.19 6.629–2.774. Kokoro multi-lang 7.635–3.191. ([sherpa RTF table](https://k2-fsa.github.io/sherpa/onnx/tts/pretrained_models/rtf.html)) | `OfflineTts` in the official Rust API. Piper and Kokoro configs are published, including a Kokoro example. ([kokoro-en-v0_19 Rust sample](https://k2-fsa.github.io/sherpa/onnx/tts/all/English/kokoro-en-v0_19.html)) Keep it out of the root workspace, same rule as `galion-piper-rt`, because it links ONNX Runtime. Output rate depends on the model: Kokoro pages say 24000 Hz, Matcha LJSpeech says 22050 Hz with `vocos-22khz-univ.onnx`. |
| [thewh1teagle/sherpa-rs](https://github.com/thewh1teagle/sherpa-rs) | 313 | 2026-03-08 | MIT | Rust | not measured (bindings) | Deprecated and archived. The README points at the official sherpa-onnx Rust API. Do not start new work here. |
| [thewh1teagle/piper-rs](https://github.com/thewh1teagle/piper-rs) | 67 | 2026-05-21 | MIT (`Cargo.toml`; GitHub's licence field is empty) | Rust | not measured in the repo. It loads Piper ONNX through `ort` `=2.0.0-rc.12`. The README's "pure Rust" line is the wrapper; inference is ONNX Runtime. | Same voices as the A21 pin, in process. Our tree already runs those voices out of process on a newer `ort` rc. A second in-tree `ort` fights the workspace exclude. |
| [lucasjinreal/Kokoros](https://github.com/lucasjinreal/Kokoros) | 843 | 2026-10-05 | Apache-2.0 | Rust | No RTF in the README. One Mac M2, 8-core, 24 GB figure for the OpenAI server: 1 instance, TTFA 1.44 s and total 19.0 s on a long paragraph; 2 instances, TTFA 2.44 s and total 16.1 s. Audio duration of that paragraph is not stated, so this is not an RTF. README says the default WAV rate is 24 kHz. | ONNX Kokoro. 24 kHz matches the heartbeat with no resample. Weights: Apache-2.0 on the model card. ([hexgrad/Kokoro-82M README](https://huggingface.co/hexgrad/Kokoro-82M/raw/main/README.md)) The same README now points at Crane as the newer engine. |
| [lucasjinreal/Crane](https://github.com/lucasjinreal/Crane) | 538 | 2026-11-16 | MIT | Rust | not measured here | Candle-based engine the Kokoros author calls the cleaner Kokoro path. Not read past the repository description. Speed is not measured until a named-CPU run exists. |
| [PartiiGames/text-to-speech](https://github.com/PartiiGames/text-to-speech) | 0 | 2026-11-25 | README: MIT OR Apache-2.0. GitHub API: Apache-2.0 | Rust | Author's x86_64 Linux box, chip not named, burn-flex CPU, RTF = synth/audio. "Hello! I'm Lindii." 1.49 s audio: RTF 0.18 on 1 thread, 0.07 on 4. A longer line: 0.10 and 0.05. A 25-word line: 0.12 and 0.06. First audio of a 3-sentence reply: 139 ms at 1 thread, 65 ms at 4, warm. Sample rate 22050. | Piper VITS graph rewritten on burn 0.22.1, no ONNX Runtime in the product path. One voice so far (`en_US-hifi_tts_92-medium`, weights CC-BY-4.0). Resblock type 1 and multi-speaker are listed as not done, so the A21 LJSpeech medium graph is not this voice. Three days old on the day of this note. Reproduce the bench before depending on it. |
| [madushan1000/piper_rs](https://github.com/madushan1000/piper_rs) | 2 | 2026-04-06 | AGPL-3.0 | Rust | not measured | Piper/VITS on burn. AGPL is fine for a private experiment and a poor fit for linking into this MIT tree. |
| [pykeio/ort](https://github.com/pykeio/ort) | 2630 | 2026-11-27 | Apache-2.0 (the crate; ONNX Runtime's own licence is separate) | Rust | not measured as a TTS | Already the library inside `galion-piper-rt`. Not a voice. |
| [huggingface/candle](https://github.com/huggingface/candle) | 21441 | 2026-11-27 | Apache-2.0 | Rust | not measured as a TTS | Tensor library. No FARGAN example turned up. TTS use below is other people's crates. |
| [tracel-ai/burn](https://github.com/tracel-ai/burn) | 16366 | 2026-11-28 | Apache-2.0 | Rust | not measured as a TTS | Tensor library. Partii pins 0.22.1 and uses the `burn-flex` CPU backend. Metal, Vulkan, and WebGPU are library backends, not measured voice speeds. |
| [SpenserCai/tts-rs](https://github.com/SpenserCai/tts-rs) (`candle-tts`) | 2 | 2026-10-16 | MIT | Rust | not measured | Candle wrappers for Qwen and CosyVoice, with `cuda` and `metal` features. Those models are the large ones. No CPU RTF was found. Not the laptop-first path. |
| [jpreprocess/jbonsai](https://github.com/jpreprocess/jbonsai) | 14 | 2026-11-25 | BSD-3-Clause | Rust | not measured | HTS Engine rewrite. Japanese statistical parametric speech, not a neural vocoder. Quality bar for this note is neural. Listed so it is not mistaken for one. |

### Small and zero-star Rust voice repos

Included because the brief asked for them. None of these published a CPU RTF that this search found, except Partii above.

| Project | Stars | Last push | Licence | Note |
|---|---:|---|---|---|
| [vivym/piper-sdk-rs](https://github.com/vivym/piper-sdk-rs) | 3 | 2026-05-05 | MIT | Another Piper SDK. Speed not measured. |
| [WrldEngine/piper-tts-rs](https://github.com/WrldEngine/piper-tts-rs) | 2 | 2026-01-12 | GPL-3.0 | "Direct binding." GPL. Speed not measured. |
| [gyroing/piper-rs](https://github.com/gyroing/piper-rs) | 0 | 2024-02-11 | MIT | Name collision with thewh1teagle's crate. Last push 2024. |
| [bcdeosce/BCDE-piper-vozz-rs](https://github.com/bcdeosce/BCDE-piper-vozz-rs) | 0 | 2026-10-07 | MIT | Piper ONNX plus a Portuguese G2P. Speed not measured. |
| [mdenil/kokoro-rust](https://github.com/mdenil/kokoro-rust) | 1 | 2026-09-27 | Apache-2.0 | Description says batch TTS on a local GPU. |
| [RohanAwhad/kokoro-rust](https://github.com/RohanAwhad/kokoro-rust) | 0 | 2026-06-01 | none on the API | "rust port of kokoro-tts." Speed not measured. |
| [seba9989/Kokoro-Rust-PL](https://github.com/seba9989/Kokoro-Rust-PL) | 0 | 2026-09-23 | none on the API | Kokoro ONNX plus a Polish phonemiser. Speed not measured. |
| [danielclough/vibevoice-rs](https://github.com/danielclough/vibevoice-rs) | 68 | 2026-01-30 | MIT | VibeVoice clone/multi-speaker. No CPU RTF found. Too large to assume it hits real time. |
| [DevMan57/indextts2-rust](https://github.com/DevMan57/indextts2-rust) | 6 | 2026-02-11 | none on the API | IndexTTS2 on Candle. README text in search points at CUDA. CPU speed not measured. |
| [TrevorS/qwen3-tts-rs](https://github.com/TrevorS/qwen3-tts-rs) | 152 | 2026-02-06 | none on the API | Qwen3-TTS. No CPU RTF found. |

### Published full-engine speeds that are not Rust, and matter anyway

These are the numbers a Rust binding would inherit, because the model is the cost.

On an Intel i9-13900K, Linux under WSL2, `taskset` to performance cores, RTF = wall time / audio, median of three texts after one warmup, `piper-tts` 1.8.0 and `kokoro-onnx` 0.6.1 fp32: Piper `en_US-ljspeech-medium` RTF 0.058 at 1 thread and 0.021 at 4 (first audio 180 ms / 283 ms). Piper `en_US-ljspeech-high` RTF 0.425 and 0.124. Kokoro-82M fp32 RTF 0.517 and 0.172, first audio 1.5 s on the short text and 9.6 s on a ~17 s paragraph, because that call synthesises the whole utterance before returning. Peak RSS 503 MB for Piper medium and 1246 MB for Kokoro, interpreter included. The int8 Kokoro was slower than fp32 on this CPU. ([VoxRT, Hugging Face blog](https://huggingface.co/blog/VoxRT/small-cpu-text-to-speech-models-compared-piper-kok))

On a 4-core Xeon Platinum 8272CL, no GPU, one vendor's bench: Kokoro-82M ONNX mean RTF 0.641, PyTorch 0.665. UTMOS about 4.44–4.46. Pocket TTS mean RTF 0.714. ([heyneo.com CPU bench](https://heyneo.com/blog/kokoro-supertonic-inflect-nano-pocket-tts-cpu-benchmark)) This is a company blog. The method is described (5 reps, 6 lengths, UTMOS). It is a second laptop-class point, not a substitute for the VoxRT table.

On a 2-core ARM Neoverse-N1, no GPU, the same author's corrected archive: Piper French medium voices at 2 threads, RTF 0.121 and 0.221 (×8.24 and ×4.53). Kokoro-82M at 2 threads, audio/compute ×0.869 (slower than real time); at 1 thread ×0.518. espeak phonemisation inside `kokoro-onnx` 0.6.1 is under a process-wide lock, so extra threads do not scale that step. ([obole-ia/tts-cpu-benchmark](https://github.com/obole-ia/tts-cpu-benchmark), [sherpa-onnx discussion 3968](https://github.com/k2-fsa/sherpa-onnx/discussions/3968))

Reading those three together: Piper medium is faster than real time on a Pi 4, on a 2-core N1, and on a 13900K. Kokoro is faster than real time on the 13900K and the 4-core Xeon, and slower than real time on the Pi 4 and the 2-core N1. No Snapdragon SKU and no Apple chip has a Kokoro or Piper RTF in the sources above. Kokoros's Mac M2 table is a latency of an API server, not an RTF.

## 2. Other fast CPU vocoders (comparison only)

FARGAN stays the vocoder. These are here so a later argument to swap it has numbers attached. They all want mel spectra or codec tokens, not the 20 FARGAN features. A swap is a new acoustic model either way.

Machines differ. Do not rank a Vocos xRT on an EPYC against an APNet RTF on a Xeon as if they were one bench.

| Vocoder | Repo | Stars | Last push | Licence | Published CPU speed | Quality note from the same source |
|---|---|---:|---|---|---|---|
| Vocos | [gemelo-ai/vocos](https://github.com/gemelo-ai/vocos) | 1168 | 2026-08-29 | MIT | AMD EPYC 7542, PyTorch, batch 16 × 1 s, no hardware-specific kernels. Vocos CPU xRT 169.63 (13.5 M). HiFi-GAN 5.84. iSTFTNet 14.44. BigVGAN 0.40. ([Vocos, ICLR 2024](https://proceedings.iclr.cc/paper_files/paper/2024/file/6db0903efdfe9b1bbafb015c10990b78-Paper-Conference.pdf)) | iSTFT vocoder. Sherpa's Matcha English pack already calls `vocos-22khz-univ.onnx` at 22050 Hz. |
| iSTFTNet | [rishikksh20/iSTFTNet-pytorch](https://github.com/rishikksh20/iSTFTNet-pytorch) | 283 | 2025-07-15 | Apache-2.0 | Vocos paper, same EPYC setup: CPU xRT 14.44. APNet's remeasure on one Xeon E5-2680 core: RTF 0.077 (13.1×), MOS 3.87 vs natural 4.01. ([APNet, arXiv:2305.07952](https://arxiv.org/abs/2305.07952)) | Inverse STFT instead of a stack of transposed convolutions. A 12-star MIT reimplementation is [vtuber-plan/iSTFTNet](https://github.com/vtuber-plan/iSTFTNet), last push 2022-12-04. [rishikksh20/mb-istftnet-pytorch](https://github.com/rishikksh20/mb-istftnet-pytorch) is 2 stars, MIT, last push 2022-11-13. Speed of those forks: not measured. |
| HiFi-GAN v1 / v2 / v3 | [jik876/hifi-gan](https://github.com/jik876/hifi-gan) | 2382 | 2024-07-27 | MIT | APNet, one Xeon E5-2680 core: v1 RTF 0.57 (1.76×), MOS 3.99; v2 RTF 0.30 (3.28×), MOS 3.86. Autovocoder, i9-10850K, utterance at a time, PyTorch: v1 xRT 6.76, v3 xRT 42.18. ([Webber et al., Autovocoder](https://www.pure.ed.ac.uk/ws/files/332111864/Autovocoder_WEBBER_DOA15022023_AFV_CC_BY.pdf)) FARGAN demo complexity label: v1 38.5 GFLOPS, v3 2.8 GFLOPS. | v3 is the small generator. Piper's decoder is a HiFi-GAN generator, which is why Piper's RTF above already includes a vocoder. |
| MB-MelGAN | [kan-bayashi/ParallelWaveGAN](https://github.com/kan-bayashi/ParallelWaveGAN) | 1646 | 2024-04-22 | MIT | APNet, same Xeon core: RTF 0.054 (18.4×), MOS 3.82 against HiFi-GAN v1 at 3.99. | Fast on that one core, and the MOS on that page is the worst of the neural rows. |
| APNet | [YangAi520/APNet](https://github.com/YangAi520/APNet) | 35 | 2023-06-16 | none on the API | One Xeon E5-2680 core: RTF 0.068 (14.7×), MOS 3.93, against HiFi-GAN v1 RTF 0.57 and MOS 3.99. A later paper on an i7-14700F lists APNet CPU RTF 0.030. ([arXiv:2507.20731](https://arxiv.org/pdf/2507.20731)) | Predicts amplitude and phase, then inverse STFT. All-frame, so it suits a CPU better than a sample-autoregressive net. Licence of the repo was not detected. |
| FreeV | [BakerBunker/FreeV](https://github.com/BakerBunker/FreeV) | 99 | 2024-07-04 | MIT | One Xeon Platinum 8369B core: FreeV RTF 0.036, Vocos 0.028, APNet2 0.062, HiFi-GAN 0.062, iSTFTNet 0.409. 18.2 M parameters. ([FreeV, arXiv:2406.08196](https://arxiv.org/html/2406.08196)) On an i7-14700F the later paper lists FreeV CPU RTF 0.0139. | Pseudo-inverse mel initialisation plus a smaller amplitude net. The iSTFTNet number on this page (0.409) does not match APNet's 0.077. Different code, different CPU. Both are reported. |
| LPCNet | [xiph/LPCNet](https://github.com/xiph/LPCNet) | 1224 | 2024-09-21 | BSD-3-Clause | Shoestring paper, C with AVX2 and NEON, duty = percent of one core to stay real-time. Proposed 192-unit model: 2.8% of an i7-10810U, 7.1% of a 2.5 GHz Neoverse N1, 38% of a 1.5 GHz Cortex-A72, 92% of a 1.4 GHz Cortex-A53. The 640-unit model misses real time on the A72 (150%) and the A53 (350%). ([arXiv:2202.11169](https://arxiv.org/abs/2202.11169)) Autovocoder, C LPCNet on an i9-10850K: xRT 1.50, and the author notes it does not use the extra cores. FARGAN demo label: 2.8 GFLOPS. | Valin marked it superseded by FARGAN in October 2024. This is still the only published phone-class (Cortex-A72 / A53 / N1) neural-vocoder duty table found. It is not a Snapdragon part number. |
| Full-band LPCNet | paper only | — | — | not stated | Abstract: real-time 48 kHz on one CPU core, where the stock LPCNet is 16 kHz. The RTF table in the IEEE page was not copied out in full here, so no numeric RTF is stated. ([IEEE 9455356](https://ieeexplore.ieee.org/document/9455356)) | A maintained repository URL was not confirmed in this pass. |
| WaveRNN | [fatchord/WaveRNN](https://github.com/fatchord/WaveRNN) | 2188 | 2022-07-02 | MIT | Autovocoder, PyTorch, i9-10850K: xRT 0.47, slower than real time. | Sample-autoregressive. LPCNet is the CPU fork that made this class fit a phone. No maintained NEON WaveRNN fork with a published mobile RTF turned up. |
| SNAC | [hubertsiuzdak/snac](https://github.com/hubertsiuzdak/snac) | 780 | 2024-11-19 | MIT | not measured | Codec, not a mel vocoder. 24 kHz variant is non-causal: a streaming TTS has to decode an overlap and keep the middle. ([streaming-speech book, ch. 11](https://book.rockyshi.dev/streaming-speech/chapters/11-neural-audio-codecs/)) |
| Mimi | [kyutai-labs/moshi](https://github.com/kyutai-labs/moshi) | 11611 | 2026-09-09 | Apache-2.0 | One person's decode on 4 threads of an i5-12600K: RTF 0.043 (8 codebooks), 0.033 (16), 0.034 (32). Not a paper. ([same chapter](https://book.rockyshi.dev/streaming-speech/chapters/11-neural-audio-codecs/)) | 24 kHz, causal, 12.5 Hz frames. That rate matches the heartbeat. It needs codec tokens, not text and not FARGAN features. `crates/galion-mimi` is a stub and ships no weights. |

HiFi-GAN v1 at RTF 0.57 on one Xeon core is only just faster than real time. That is the quality anchor FARGAN claims to match at 0.6 GFLOPS. Vocos and FreeV are much faster on the CPUs in their papers and they are mel vocoders, so they do not drop into `fargan_synthesize`.

## 3. Bindings so we do not rewrite FARGAN

The public Opus encode/decode API is not the vocoder API. `opus_decode` will run FARGAN inside packet-loss concealment when the library is built with the deep-PLC weights. It will not accept 20 floats from a text model. The vocoder call is `fargan_synthesize` / `fargan_synthesize_int` in `dnn/fargan.h`, which is not in the stable `opus.h` surface.

GitHub code search for `fargan_synthesize` in Rust on 2026-11-28 returned 16 hits. The ones opened by the search are files inside pure-Rust Opus ports, not a crate that compiles `dnn/fargan.c` and exports synthesis:

| Repo | Stars | Last push | Licence | What it is |
|---|---:|---|---|---|
| [SpaceManiac/opus-rs](https://github.com/SpaceManiac/opus-rs) | 122 | 2026-08-23 | MIT OR Apache-2.0 | Safe bindings to libopus via `opusic-sys`. Public API only. No `fargan_synthesize`. |
| [Lakelezz/audiopus](https://github.com/Lakelezz/audiopus) | 58 | 2023-05-09 | ISC | High-level libopus binding. Same gap. Last push 2023. |
| [restsend/opus-rs](https://github.com/restsend/opus-rs) | 59 | 2026-11-19 | `NOASSERTION` | Pure-Rust Opus. README opens with a "WARN: LLM GENERATED" badge. It maps `OPUS_SET_DRED_DURATION` and `OPUS_SET_OSCE_BWE` onto the codec. `src/dnn/fargan.rs` is part of that port. It is not a feature-file vocoder, and an LLM-generated codec is not the thing to ship as the mouth. |
| [0x4D44/ropus](https://github.com/0x4D44/ropus) | 9 | 2026-09-13 | `NOASSERTION` (README says: follow upstream Opus once `reference/` is fetched) | Rust port with a C comparison harness. The README states that FARGAN-driven PCM reconstruction for `test_opus_dred.c` is deferred. Hand-written NEON and AVX2 are also deferred; SIMD is the `wide` crate. Codec encode/decode ratios vs C are published (about 1.06× encode and 1.01× decode on an i7-14700KF, about 1.16× and 1.22× on an M1 Pro). Those ratios are the codec, not FARGAN synthesis. |
| [dignifiedquire/opurs](https://github.com/dignifiedquire/opurs) | 15 | 2026-05-02 | `NOASSERTION` | Pure-Rust Opus. Contains `src/dnn/fargan.rs`. Not audited here as a vocoder. |
| [chastabor/opus-wave](https://github.com/chastabor/opus-wave) | 0 | 2026-07-17 | `NOASSERTION` | "Rust conversion of opus C repository." Contains `src/dnn/fargan/mod.rs`. |
| [8b-is/mousiki](https://github.com/8b-is/mousiki) | 0 | 2026-02-08 | MIT | "pure Rust opus implementation." Contains `src/fargan.rs`. |
| [czyczk/ropus](https://github.com/czyczk/ropus) | not fetched | — | not stated | Code search hit `crates/opus-core/src/dnn/dred.rs` and `lpcnet.rs`. Not opened. |

None of these is a maintained FFI to `fargan_synthesize`. The binding that does not rewrite FARGAN is a few hundred lines around the C in `xiph/opus`:

- Build the Opus DNN objects the demo already builds (`fargan.c` and the weight blob the demo loads).
- Expose `fargan_init`, `fargan_load_model`, `fargan_cont`, `fargan_synthesize_int`.
- Feed 20 `f32`s, pull 160 `i16`s, eight times per 80 ms tick.
- Put that crate outside the root workspace if the build pulls in anything the lock keeps out. The C itself is not `ort`.

`fargan_demo -features` then `fargan_demo -fargan-synthesis` is the reference for bit-level behaviour. A Rust port is a second implementation of a model the C already runs. The pure-Rust repos above are codec ports, and the one that discusses FARGAN synthesis (ropus) says that path is not finished.

## 4. 16 kHz into the 24 kHz loop

16000 × 3 / 2 = 24000 exactly. 1280 × 3 / 2 = 1920 exactly. One breath-sized FARGAN block is one heartbeat frame after a rational 2:3 resample. The current Piper path does not have this luxury: 22050 → 24000 is 160/147, and `voice-stack/local-server/src/mouth.rs` uses a linear interpolator.

A band-limited upsample does not invent 8–12 kHz energy. FARGAN's output is 16 kHz, so the spectrum stops at 8 kHz. Piper medium is 22050 Hz and still has energy up to about 11 kHz. Played on the same 24 kHz device, FARGAN will sound duller in the top octave even when the vocoder is doing its job. That is physics, not a filter bug.

| Resampler | Stars | Last push | Licence | Fit |
|---|---:|---|---|---|
| [HEnquist/rubato](https://github.com/HEnquist/rubato) | 376 | 2026-11-12 | MIT OR Apache-2.0 (`Cargo.toml` 5.1.0; GitHub API says `NOASSERTION`) | The one to use. Async and synchronous sinc and polynomial resamplers, real FFT option. 16→24 is a fixed ratio. A sinc resampler has a delay; the first test has to print whatever delay the API reports and keep each tick at 1920 samples. Speed at this ratio: not measured, and it will be noise next to a vocoder. |
| [hasenbanck/resampler](https://github.com/hasenbanck/resampler) | 34 | 2026-11-23 | Apache-2.0 | "Resampler optimized for audio." No 16→24 timing found. |
| [rust-av/speexdsp-rs](https://github.com/rust-av/speexdsp-rs) | 26 | 2026-02-02 | MIT | Speex resampler bindings and a pure-Rust port. The Speex resampler is the usual small-CPU choice. No timing found for this crate at 16→24. |
| [RustedBytes/fast-audio-resampler](https://github.com/RustedBytes/fast-audio-resampler) | 4 | 2026-07-09 | MIT | Describes itself as aimed at x86, AArch64, and RISC-V. No published 16→24 RTF found. |
| [decibri/decibri-resampler](https://github.com/decibri/decibri-resampler) | 8 | 2026-07-27 | Apache-2.0 | Streaming polyphase, claims bit-exact cross-platform. Speed not measured here. |

The linear interpolator already in `mouth.rs` will hit 1920 samples from 1280, because the ratio is integral in sample counts (two in, three out, if written that way). It images. Use it only as a fallback while rubato's delay is being counted. Do not call it bandwidth extension.

### Bandwidth extension

No paper in this pass gives a CPU real-time factor for a bandwidth-extension model applied to 16 kHz FARGAN speech on a laptop or a phone. That number is **not measured**.

Options, cheapest first, none of them measured here:

1. Do nothing. Store band-limited 16 kHz audio in the 24 kHz buffer. Honest, and free. This is the first test.
2. A speech-coding spectral fold or harmonic excitation above 8 kHz. Cheap enough for a phone. Quality on this voice is not measured until someone listens.
3. A neural bandwidth extender. Typical papers (AP-BWE and similar) were not given a confirmed repository plus a CPU RTF in this pass, so no URL and no speed are stated. Treat any of them as a second project, after the vocoder is real-time and the missing octave is actually audible against Piper.
4. Skip the problem by not using a 16 kHz vocoder. Kokoro is already 24 kHz. Matcha+Vocos in sherpa is 22050 Hz. Full-band LPCNet claims 48 kHz at real time on one CPU core, in the abstract only. None of these is FARGAN.

`OPUS_SET_OSCE_BWE` in the Opus decoder extends bandwidth of audio that Opus itself decoded. It is not documented, in the pages read here, as a general 16→24 enhancer for raw FARGAN PCM. Using it that way would be a guess.

## Recommended stack

**Engine, until a feature predictor exists.** Official [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx) Rust `OfflineTts`, in its own process, not as a root-workspace dependency.

- Phone-class and Pi-class: a Piper VITS voice. Published RTF stays under 1 on a Pi 4 at one thread (0.35–0.81 depending on the voice) and at about 0.06 on one performance core of a 13900K for `en_US-ljspeech-medium`. That is the voice this tree already pins, so the new code is a host, not a new model.
- Laptop, when the quality bar is above Piper: Kokoro-82M, Apache-2.0 weights, 24 kHz, so the resampler is a no-op. Published RTF 0.17–0.52 on a 13900K and 0.64 on a 4-core Xeon. It misses real time on a Pi 4 (RTF 2.8–6.6) and on a 2-core Neoverse-N1 (×0.87). Do not put Kokoro on a small ARM core on the strength of the laptop numbers.

**Pure-Rust engine to reproduce, not to adopt yet.** [PartiiGames/text-to-speech](https://github.com/PartiiGames/text-to-speech) on burn. Zero stars, MIT OR Apache-2.0 in the README, RTF 0.05–0.18 on an unnamed x86_64, 22050 Hz, one HiFi-TTS Piper voice. If that bench repeats on our laptop, it is the way to drop ONNX Runtime without dropping Piper voices. It still does not emit FARGAN features.

**FARGAN binding.** A thin FFI to `fargan_synthesize_int` in [xiph/opus](https://github.com/xiph/opus) `dnn/fargan.c`. BSD-3-clause as in `COPYING`. Do not use `opus-rs`, `audiopus`, `ropus`, `restsend/opus-rs`, `opurs`, `opus-wave`, or `mousiki` as the vocoder. They either wrap `opus_decode` or reimplement the codec, and ropus says the FARGAN reconstruction path is deferred.

**Resampler.** [rubato](https://github.com/HEnquist/rubato) 5.1, MIT OR Apache-2.0, fixed ratio 2:3. No bandwidth extension in the first build.

**What not to do.** Do not port FARGAN to Rust, Candle, or burn. Do not add `ort` to a root workspace member. Do not feed mel frames to FARGAN. Do not quote "<1% of a core" as a Snapdragon text-to-speech result. Do not expect `horbm-breath` to move FARGAN until something turns open quotient, breathiness, nasal coupling, and mouth openness into the 20 features.

### First laptop test

One core. Release build. No GPU. Record the CPU name from `/proc/cpuinfo` or `sysctl`. Time with a clock around the synthesis call only, after the model is loaded.

1. Build `fargan_demo` from `xiph/opus` the way `dnn/torch/fargan/README.md` describes.
2. Take a real 16 kHz mono recording. `fargan_demo -features` writes the feature file. `fargan_demo -fargan-synthesis` writes PCM. This is analysis-synthesis. It is not a voice model, and it is the only test that exercises FARGAN without inventing features.
3. Write down audio duration, wall time, and RTF (wall / audio) on that one core. Also write the duty if the process was pinned.
4. In a tiny Rust bin, resample that PCM with rubato from 16000 to 24000. Assert that 1280 samples become 1920, and print the resampler delay. Listen to the 24 kHz file next to the 16 kHz file. The top octave should be empty. If it is not, the resampler is imaging and the configuration is wrong.
5. Only after that RTF is in hand: eight `fargan_synthesize_int` calls, 160 samples each, inside an 80 ms budget, and a rubato step to 1920 samples. That is the heartbeat-shaped loop. It still is not speech from text.

A text test comes later, and only with a model that emits the 20 features. That model was not found in this search.

## Sources

- [Valin, Mustafa, Büthe, FARGAN, arXiv:2405.21069](https://arxiv.org/html/2405.21069v2)
- [Opus 1.5 Released](https://www.opus-codec.org/demo/opus-1.5/)
- [FARGAN vocoder demo](https://ahmed-fau.github.io/fargan_demo/)
- [xiph/LPCNet issue 215](https://github.com/xiph/LPCNet/issues/215)
- [xiph/opus](https://github.com/xiph/opus) and [COPYING](https://github.com/xiph/opus/blob/main/COPYING)
- [dnn/fargan.h](https://gitlab.xiph.org/xiph/opus/-/blob/main/dnn/fargan.h)
- [dnn/fargan_demo.c](https://github.com/xiph/opus/blob/3da9f7a6/dnn/fargan_demo.c)
- [dnn/torch/fargan/README.md](https://github.com/xiph/opus/blob/main/dnn/torch/fargan/README.md)
- [LPCNet shoestring, arXiv:2202.11169](https://arxiv.org/abs/2202.11169)
- [Vocos, ICLR 2024 PDF](https://proceedings.iclr.cc/paper_files/paper/2024/file/6db0903efdfe9b1bbafb015c10990b78-Paper-Conference.pdf)
- [APNet, arXiv:2305.07952](https://arxiv.org/abs/2305.07952)
- [FreeV, arXiv:2406.08196](https://arxiv.org/html/2406.08196)
- [Range-null vocoder comparison, arXiv:2507.20731](https://arxiv.org/pdf/2507.20731)
- [Autovocoder PDF](https://www.pure.ed.ac.uk/ws/files/332111864/Autovocoder_WEBBER_DOA15022023_AFV_CC_BY.pdf)
- [Full-band LPCNet, IEEE 9455356](https://ieeexplore.ieee.org/document/9455356)
- [sherpa-onnx RTF table](https://k2-fsa.github.io/sherpa/onnx/tts/pretrained_models/rtf.html)
- [sherpa-onnx Kokoro Rust sample](https://k2-fsa.github.io/sherpa/onnx/tts/all/English/kokoro-en-v0_19.html)
- [sherpa-onnx Matcha LJSpeech Rust sample](https://k2-fsa.github.io/sherpa/onnx/tts/all/English/matcha-icefall-en_US-ljspeech.html)
- [VoxRT CPU TTS comparison](https://huggingface.co/blog/VoxRT/small-cpu-text-to-speech-models-compared-piper-kok)
- [obole-ia/tts-cpu-benchmark](https://github.com/obole-ia/tts-cpu-benchmark)
- [sherpa-onnx discussion 3968](https://github.com/k2-fsa/sherpa-onnx/discussions/3968)
- [heyneo CPU bench](https://heyneo.com/blog/kokoro-supertonic-inflect-nano-pocket-tts-cpu-benchmark)
- [Kokoro-82M model card](https://huggingface.co/hexgrad/Kokoro-82M/raw/main/README.md)
- [Neural codecs chapter, Mimi and SNAC](https://book.rockyshi.dev/streaming-speech/chapters/11-neural-audio-codecs/)
- Repositories linked in the tables above, read through the GitHub API on 2026-11-28.
