# Credits

Licenses below are the ones the package metadata and the upstream license files state. "Permissive" here means MIT, Apache-2.0, BSD, 0BSD, Unlicense, or Zlib. No neural weights are compiled into this workspace. CHIMERA is a physical model: code only, no weight file.

## This workspace

`s1-chimera`, `s2-speak`, and `horbm-duplex-poc` are MIT. No weights.

The 7881 duplex server also reads `voice-stack/horbm-prefix` (MIT). That crate's map is the `fst` crate by Andrew Gallant (BurntSushi), MIT OR Unlicense, permissive, no weights. The built index is not compiled in and is not committed. See `voice-stack/horbm-prefix/CREDITS.md`.

## Direct dependencies

| Package | Version | Code license | Weights | Grant |
|---|---|---|---|---|
| chimera | 0.2.1, git rev `68b4bc7b68c33a458ec784f3f58a76672f1c7a19` | MIT, Jameson Hodge, <https://github.com/jamesondh/chimera-vocal-synth> | none | permissive |
| flate2 | 1.1.11 | MIT OR Apache-2.0 | none | permissive |
| serde_json | 1.0.154 | MIT OR Apache-2.0 | none | permissive |

CHIMERA is not vendored. Cargo fetches that commit.

## Transitive dependencies

From `cargo metadata` on this workspace. None of these is a model.

| Package | Version | Code license | Weights | Grant |
|---|---|---|---|---|
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | none | permissive |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | none | permissive |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 | none | permissive |
| itoa | 1.0.19 | MIT OR Apache-2.0 | none | permissive |
| libm | 0.2.16 | MIT | none | permissive |
| memchr | 2.8.3 | Unlicense OR MIT | none | permissive |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 | none | permissive |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | none | permissive |
| quote | 1.0.47 | MIT OR Apache-2.0 | none | permissive |
| serde | 1.0.229 | MIT OR Apache-2.0 | none | permissive |
| serde_core | 1.0.229 | MIT OR Apache-2.0 | none | permissive |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 | none | permissive |
| simd-adler32 | 0.3.10 | MIT | none | permissive |
| smallvec | 1.16.6 | MIT OR Apache-2.0 | none | permissive |
| syn | 3.0.10 | MIT OR Apache-2.0 | none | permissive |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | none | mixed: MIT/Apache are permissive; Unicode-3.0 is the Unicode data license and is more restrictive than those |
| zlib-rs | 0.6.9 | Zlib | none | permissive |
| zmij | 1.0.23 | MIT | none | permissive |

## Optional data, not compiled in

CMUdict, fetched by `s2-speak/scripts/fetch-dict.sh` into `s2-speak/data/` (gitignored). Carnegie Mellon University, 1993–2015. The license text shipped with CHIMERA is `public/data/CMUDICT-LICENSE.txt`: redistribution in source or binary with the copyright notice and disclaimer. That is a permissive BSD-style grant. It is a pronouncing dictionary, not a weight file. The measure gate runs without it and uses CHIMERA's letter-to-sound rules.

## m1-mouth

Joined from `cursor/m1-piper-mouth-14d4` (`c4c4d17c`). The crate's own `CREDITS.md` is the long form. Summary:

| Piece | Code license | Weights license | Grant |
|---|---|---|---|
| sherpa-onnx 2.0.3 and its Rust crate | Apache-2.0 | none | permissive |
| ONNX Runtime inside the sherpa CPU library downloaded at build time | MIT | none | permissive |
| rubato 0.16.2 | MIT OR Apache-2.0 | none | permissive |
| serde_json | MIT OR Apache-2.0 | none | permissive |
| Piper trainer (not compiled) | MIT | — | permissive |
| `en_US-ljspeech-medium` voice, fetched, not committed | public domain dataset, trained from scratch (MODEL_CARD) | public domain | permissive |
| Matcha-TTS code (not compiled) | MIT | — | permissive |
| icefall recipe | Apache-2.0 | — | permissive |
| Vocos code (not compiled) | MIT | — | permissive |
| Matcha icefall weights and `vocos-22khz-univ.onnx`, fetched, not committed | Apache-2.0, per sherpa-onnx issue 4265 (21 November 2026), LJ Speech public domain | Apache-2.0 | permissive |
| `lexicon-en-us.txt`, fetched, not committed | no SPDX line; CMUdict notice is an unrestricted grant with a request for acknowledgement | none | permissive |
| `vosk-model-small-en-us-0.15`, fetched, not committed, used by `wer.sh`. Used when `GALION_VOSK_MODEL` points at it, or when lgraph is absent. | Apache-2.0 (vosk-api / libvosk code) | Apache-2.0 | permissive |
| `vosk-model-en-us-0.22-lgraph`, fetched by `scripts/fetch-vosk-lgraph.sh` into gitignored `data/asr/`. Used when `GALION_VOSK_MODEL` is unset and the files are present. | Apache-2.0 (same vosk-api / libvosk code, no weights in that repo) | Apache-2.0 | permissive |

espeak-ng and piper-phonemize are GPL-3.0-or-later (restrictive). This workspace does not link them. The fetch scripts delete `espeak-ng-data` from the archives. The successor Piper engine at `OHF-Voice/piper1-gpl` is GPL-3.0-or-later (restrictive) and is not used.

## m2-expressive

Joined from `cursor/m2-expressive-9dc2` (`dce6ea2b`). The crate's own `CREDITS.md` is the long form. Summary:

| Piece | Code license | Weights license | Grant |
|---|---|---|---|
| Gesture scores in this crate | MIT | none | permissive |
| CHIMERA `68b4bc7b` | MIT, Jameson Hodge | none (the airway is code) | permissive |
| Xiph Opus FARGAN, vendored files under `m2-expressive/vendor/opus/` | BSD-3-Clause (`vendor/opus/COPYING`) | none in git | permissive |
| FARGAN tables `fargan_data.c` / `fargan_data.h`, fetched by `fetch.sh`, not committed | published by Xiph with the Opus tree; treated as BSD-3-Clause | BSD-3-Clause | permissive |
| rubato 0.16 | MIT OR Apache-2.0 | none | permissive |
| cc (build only) | MIT OR Apache-2.0 | none | permissive |

Goldfinch (Flock Speech) suggested the tag names and mood-scaled nonverbals. Its code and voice weights are Apache-2.0 (permissive). Its Vocos weights are MIT (permissive). Its phonemizer and espeak-ng are GPL-3.0 (restrictive) and are not used. No Flock Speech source is copied. Kokoro is not a dependency.
