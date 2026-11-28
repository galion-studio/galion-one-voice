# Optional mouths

Area: HORBM mouths (`horbm-poc/m1-mouth`, the duplex mouth pick, and every other TTS switch in this repo). Live path is `samantha-local` duplex on 7881. A miss stays `I don't know.`

## Which mouth 7881 uses

From `horbm-poc/README.md` laptop R3 table (i7-13620H, 2026-11-28, SHA `6da93975`). All four `--measure` mouths passed the timing gate. The kettle WAV is the intelligibility row.

| Mouth | rtf | mouth p95 | kettle first audio | kettle WER | 7881 |
| --- | ---: | ---: | ---: | ---: | --- |
| Matcha (duplex default) | 0.0229 | 21.247 ms | 155 ms | 0.6667 | default when files exist |
| Piper | 0.0242 | 20.578 ms | 254 ms | 0.8333 | fallback when Matcha files are missing |
| CHIMERA | 0.0128 | 11.171 ms | not in that table | S2 text 0.3548 / 0.2581 | off |
| stub | 0.0002 | 0.030 ms | tone | n/a | last fallback |

Piper's kettle first audio is over the 200 ms bar. CHIMERA is the fastest body and the less clear mouth. Matcha is the one that passed timing and stayed under 200 ms on that kettle line.

Unset `GALION_DUPLEX_MOUTH` and no `--mouth`: Matcha if `voice_files(Matcha)` is ready, else Piper if its files are ready, else the tone. `auto` is the same pick. An explicit name is kept when that voice is on disk, and falls back the same way when it is not. `chimera` is an error.

`GET /health` fields: `mouth` (the one that will speak), `matcha` (`on` or `off`), `matcha_why` (`files present`, `files missing`, `piper selected`, `piper files missing`, `stub selected`, or `half-duplex`).

## Inventory

| Part | File:line | What it does | How it is enabled now | Default | Useful for 7881 live voice? | License |
| --- | --- | --- | --- | --- | --- | --- |
| Matcha (sherpa-onnx) | `horbm-poc/m1-mouth/src/mouth.rs:174`, `horbm-poc/s3-duplex/src/select.rs:68` | Icefall LJ Speech acoustic model plus Vocos, on a worker thread. The 80 ms tick copies a frame. | On when the files are under `HORBM_DATA` or `horbm-poc/data`. `--mouth matcha` forces it. | On when files exist | Yes. Clearest mouth that also met the kettle first-audio bar. | Code: sherpa-onnx Apache-2.0, ONNX Runtime MIT, Matcha-TTS MIT, icefall Apache-2.0, Vocos MIT. All permissive. Weights: Apache-2.0 (sherpa-onnx issue 4265) plus LJ Speech public domain. Permissive. |
| Piper (sherpa-onnx) | `horbm-poc/m1-mouth/src/mouth.rs:167`, `horbm-poc/s3-duplex/src/select.rs:84` | Same worker, `en_US-ljspeech-medium`. | Fallback when Matcha files are missing, or `--mouth piper`. | Off while Matcha files exist | Yes, as the fallback. The measure gate passed. The kettle first audio did not. | Code: sherpa-onnx Apache-2.0, ONNX Runtime MIT, Piper trainer MIT. Permissive. Weights: LJ Speech public domain, trained from scratch. Permissive. |
| Tone stub | `horbm-poc/s3-duplex/src/select.rs:91` | Silence-or-tone mouth so the process still starts. | Used when neither voice is on disk, or `--mouth stub`. | Off when a voice file exists | Yes, only as the last fallback. It is not speech. | Code: this repo, MIT. Permissive. Weights: none. |
| CHIMERA | `horbm-poc/s3-duplex/src/select.rs:72`, `horbm-poc/s3-duplex/src/chimera_mouth.rs` | Physical airway. The poc binary still accepts `--mouth chimera`. | Refused by `samantha-local`. | Off | No. Faster on the measure gate, worse intelligibility, and the server already refused it. | Code: MIT (jamesondh/chimera-vocal-synth `68b4bc7b`). Permissive. Weights: none. |
| `m1-say --engine` | `horbm-poc/m1-mouth/src/bin/m1-say.rs:47` | Bench binary. Piper unless `--engine matcha`. | Explicit flag. Not the server. | Piper | No. The measured benches stay explicit. The server pick is separate. | Same licenses as the Matcha and Piper rows. |
| rubato resample | `horbm-poc/m1-mouth/Cargo.toml:15`, `horbm-poc/m1-mouth/src/resample.rs:5` | 22050 Hz model audio to 16 kHz. | Always compiled into `m1-mouth`. Not a flag. | On | Yes, and it already runs inside Matcha and Piper. Nothing to switch. | Code: MIT OR Apache-2.0. Permissive. Weights: none. |
| espeak-ng / piper-phonemize | `horbm-poc/m1-mouth/scripts/fetch-matcha.sh:19`, `horbm-poc/m1-mouth/scripts/fetch-voice.sh` | Phonemizer data shipped inside the voice archives. | Deleted by the fetch scripts. Not linked. | Off | No. GPL. The lexicon replaces it. | Code: GPL-3.0-or-later. Restrictive. Weights: n/a. |
| Half-duplex `--features piper` | `voice-stack/local-server/Cargo.toml:22`, `voice-stack/local-server/src/mouth.rs:30` | `galion-tts-piper` for `--half-duplex` only. The default build is a tone. | Cargo feature, off. | Off | No. 7881 is the duplex loop, which already speaks through sherpa. A second Piper stack is not needed. | Crate code: MIT. Permissive. Voice: same LJ Speech pack, public domain, permissive. The legacy `piper` CLI it can spawn is the MIT trainer, not `piper1-gpl`. |
| `GALION_MOUTH=native` | `voice-stack/local-server/src/mouth.rs:284` | Half-duplex text on the socket, no PCM. | Env `native`, `horbm`, or `text`. | Off | No. Live voice needs audio. | Code: MIT. Permissive. Weights: none. |
| s711 clone | `voice-stack/local-server/src/mouth.rs:187` | Chatterbox clone. | `GALION_VOICE_DEVICE=cuda` plus a local wav and checkpoint. | Off | No. CUDA. CPU real-time is not established. | Crate code: MIT. Permissive. Chatterbox weights are not audited here and are not fetched. Not wired. |
| `horbm-voice` Piper feature | `horbm/crates/horbm-voice/Cargo.toml:17`, `horbm/crates/horbm-voice/src/piper_mouth.rs:3` | Optional adapter around `galion-tts-piper`. | `--features piper`. Not what `samantha-local` duplex opens. | Off | No. The live mouth is `m1-mouth`. | Same as the half-duplex Piper row. |
| `horbm-duplex` Piper feature | `horbm/crates/horbm-duplex/Cargo.toml:33` | Older duplex crate. Warm Piper via `galion-ml-voice`. | `--features piper`. Off. `samantha-local` uses `horbm-duplex-poc`. | Off | No. A second duplex mouth. | Code: MIT. Permissive. Weights: the stock `en_US-ljspeech` pack, public domain, permissive. |
| `GALION_PIPER_LEGACY` | `voice-stack/tts-piper-stream/src/piper.rs:5` | Skip `galion-piper-rt` and use the `piper` CLI. | `GALION_PIPER_LEGACY=1`. | Off | No. The duplex mouth does not go through this process. | Code: MIT. Permissive. Weights: pinned LJ Speech onnx, public domain, permissive. |
| Mouth HTTP server | `voice-stack/mouth/serve.py:290`, `voice-stack/mouth/device.py:5` | Separate Piper process on `127.0.0.1:8002`. CUDA only if `GALION_TTS_DEVICE=cuda` and the library loads. | Started by hand. Does not run inside `samantha-local`. | Off | No. A second listener. 7881 already has a mouth. GPU stays off. | Code: MIT. Permissive. Weights: Piper LJ Speech, public domain, permissive. |
| Flite (e2e and soak) | `horbm/crates/horbm-e2e/src/mouth.rs:34`, `horbm/crates/horbm-soak/src/mouth.rs:3` | Smoke and soak fallback when Piper is absent and `libflite` opens. | Automatic inside those tools only. `GALION_FLITE_VOICE` defaults to `slt`. | Off for 7881 | No. Robotic fallback for a different binary. | Code: CMU flite, BSD-style (repo note in `docs/galion-voice-v2/symphony/COMPILER.md`). Permissive. Weights: the bundled voice ships with that library. Permissive. |
| `piper1-gpl` | `horbm-poc/m1-mouth/CREDITS.md` | Successor Piper engine. Not a dependency. | Not compiled. | Off | No. GPL-3.0-or-later. | Code: GPL-3.0-or-later. Restrictive. Weights: not used. |
