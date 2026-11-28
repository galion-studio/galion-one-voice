# Credits

Original code in this crate (gesture scores, the Rust wrappers, the bench, and the fallback oscillator) is MIT, same as G.A.L.I.O.N. The gesture scores have no weights.

## Flock Speech ideas

Goldfinch ([flockspeech/flockspeech](https://github.com/flockspeech/flockspeech)) suggested the tag set and mood-scaled nonverbal sounds: `[breath]`, `[laugh]`, `[sigh]`, and a nasal backchannel. This crate copies that idea only. No Flock Speech source, ONNX file, or phonemizer is included.

- Their code and Goldfinch voice weights: Apache-2.0. Permissive.
- Vocos weights: MIT. Permissive.
- phonemizer and espeak-ng: GPL-3.0. Restrictive. Not used.

## CHIMERA and s1-chimera

- CHIMERA: [jamesondh/chimera-vocal-synth](https://github.com/jamesondh/chimera-vocal-synth), commit `68b4bc7b68c33a458ec784f3f58a76672f1c7a19`. MIT, Jameson Hodge. Permissive. No separate weights file; the airway is code.
- `s1-chimera`: git dependency on this repo at `4fe2b9dc46ddc175f56521d4c1b0c6a084c13612` (`cursor/s1-chimera-horbm-71d4`). MIT. Not edited. `BodyFrame` and `ChimeraMouth` are used as published.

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

## cc

- Build dependency only. MIT OR Apache-2.0. Permissive. No weights.
