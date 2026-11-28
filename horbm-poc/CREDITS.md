# Credits

Licenses below are the ones the package metadata and the upstream license files state. "Permissive" here means MIT, Apache-2.0, BSD, 0BSD, Unlicense, or Zlib. No neural weights are compiled into this workspace. CHIMERA is a physical model: code only, no weight file.

## This workspace

`s1-chimera`, `s2-speak`, and `horbm-duplex-poc` are MIT. No weights.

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

## Not in this workspace

Piper, Matcha, Kokoro, Goldfinch, and FARGAN are not dependencies here. No weight file for any of them is downloaded. `--mouth piper` is the name `horbm-poc/m1-mouth` will fill. rubato is not linked; the duplex mouth renders CHIMERA at 16 kHz.
