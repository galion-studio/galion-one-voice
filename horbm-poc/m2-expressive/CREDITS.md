# Credits

Original code in this crate (the nonverbal synthesizer, the Rust wrappers, the bench) is MIT, same as G.A.L.I.O.N. There is no weights file for that synthesizer.

## Xiph Opus FARGAN

- Project: [xiph/opus](https://github.com/xiph/opus)
- Pinned commit: `ba1d664ca860a1154afa31081cd2a3f72fc8f2b1`
- Files: `vendor/opus/`, copied from that commit. `dnn/fargan.c`, `dnn/fargan.h`, and `dnn/nnet.c` drop headers this crate does not build (LPCNet encoder, PLC, DRED, PitchDNN). The synthesis math is the upstream math. `dnn/fargan_defs.h` is ours and only holds constants from those headers.
- Code license: BSD-3-Clause. See `vendor/opus/COPYING`. Permissive.
- Weights: official dump `fargan_sq1Ab_adv_50`, files `fargan_data.c` and `fargan_data.h` inside `opus_data-a5177ec6fb7d15058e99e57029746100121f68e4890b1467d4094aa336b6013e.tar.gz` from `https://media.xiph.org/opus/models/`. That is the tarball `autogen.sh` downloads at the pinned commit. The tarball has no license file of its own. It is published by Xiph.Org with the Opus tree, whose license is BSD-3-Clause. Treat the weights as BSD-3-Clause. Permissive.
- `fetch.sh` downloads the tables into `horbm-poc/data/fargan/`. They are not committed.
- The same minimal-file idea is described by [M17-Project/Codec2-mod-neural](https://github.com/M17-Project/Codec2-mod-neural) `third_party/opus/sync.sh`. That project is LGPL-2.1 (restrictive). None of its source is copied here.

## rubato

- Crate: `rubato` 0.16
- Code license: MIT OR Apache-2.0. Permissive.
- Weights: none.

## Goldfinch, not linked

- Project: [flockspeech/flockspeech](https://github.com/flockspeech/flockspeech), voice Goldfinch
- Code license: Apache-2.0. Permissive.
- Voice weights: Apache-2.0 (`NOTICE`: the ONNX files under `src/flockspeech/models/goldfinch/`). Permissive.
- Vocos vocoder weights: MIT, Charactr Inc. Permissive.
- Phonemizer and espeak-ng, which the text path installs: GPL-3.0. Restrictive. Not included in their package, and not linked here.
- Training audio: DisfluencySpeech, Apache-2.0. Switchboard transcripts are LDC. We do not ship that audio.
- Not used at runtime. See the README for why.

## cc

- Build dependency only. MIT OR Apache-2.0. Permissive. No weights.
