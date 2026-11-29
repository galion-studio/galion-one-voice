# Optional parts: Galion One server

Area: `samantha-local` (`voice-stack/local-server`). `GET /health` field `optional` is a list of `{part, state, reason}`. `state` is `on` or `off`. A missing file stays off. Nothing here writes knowledge cards.

Server code is MIT (permissive). No new dependency was added.

| Part | File:line | What it does | How it is enabled now | Default when nothing is on disk and no flag is set | Useful for 7881 live voice? | License |
|---|---|---|---|---|---|---|
| duplex | `voice-stack/local-server/src/main.rs:33`, `optional.rs:141` | Mic loop is the in-process duplex tick. | On unless `--half-duplex`. | on | yes. It is the live loop. | Server MIT, permissive. No weights. |
| half_duplex | `main.rs:94`, `optional.rs:150` | Previous POST path (`live.rs`). | `--half-duplex`. | off | no. The live page uses duplex. | Same MIT code. |
| prefix_index | `duplex_mode.rs:126`, `optional.rs:267` | P(end of turn) and a next-word draft. The draft is not spoken. | `GALION_PREFIX_INDEX`, else the first `prefix.fst` already in `voice-stack/horbm-prefix/index` or `/mnt/g/galion/work/horbm-prefix/index`. | off | yes. End-of-turn uses it. | Code: `fst` MIT OR Unlicense, permissive, no weights. The built `prefix.fst` is research-only (dialogue mix includes CC BY-NC and CC BY-NC-SA, restrictive). |
| convo_replies | `duplex_mode.rs:164`, `optional.rs:281` | Short partner line from the English pack. A miss stays `I don't know.` | `GALION_CONVO_REPLIES`, else the same index dir when both `replies.fst` and `replies.pack` exist. | off | yes. "how are you" has no card. | Same `fst` code, permissive. `replies.pack` text is the same research-only mix, restrictive. |
| vosk | `duplex_mode.rs:683`, `optional.rs:295` | Streaming ear. Silent ear hears nothing. | `GALION_VOSK_MODEL` if that directory is complete, else small-en under `weights/asr` or `horbm-poc/data/asr`, else lgraph only if small is absent. | off (ear silent) | yes. Without it every turn misses. | libvosk code Apache-2.0, permissive. `vosk-model-small-en-us-0.15` weights Apache-2.0, permissive. |
| vosk_lgraph | `optional.rs:348` | Bigger CPU acoustic model. | On only when the resolved model path is the lgraph directory. | off | no while the small model is present. The small model stays the default. | Weights Apache-2.0, permissive. Same libvosk code. |
| vosk_lib | `optional.rs:329` | `libvosk.so` for the ear. | `GALION_VOSK_LIB` if that file exists, else `weights/asr/libvosk/libvosk.so`, else the loader name `libvosk.so`. | off until a file or the system name loads. The ear reports the result in `asr`. | yes. The ear cannot open without it. | Apache-2.0, permissive. No weights. |
| piper_voice | `optional.rs:183`, `horbm-poc/m1-mouth/src/mouth.rs:164` | Sherpa Piper LJ Speech, the duplex mouth. | On when `--mouth` / `GALION_DUPLEX_MOUTH` is `piper` (the default) and the onnx, tokens, and lexicon are under `HORBM_DATA` or `horbm-poc/data`. | off until `fetch-voice.sh` has been run. | yes. It is the voice the page plays. | sherpa-onnx code Apache-2.0, permissive. ONNX Runtime inside it MIT, permissive. `en_US-ljspeech-medium` public domain, permissive. espeak-ng-data is GPL-3.0, restrictive; `fetch-voice.sh` deletes it and the mouth uses the lexicon. |
| matcha | `main.rs:89`, `optional.rs:190` | Alternate sherpa mouth. | `--mouth matcha` or `GALION_DUPLEX_MOUTH=matcha`, and only if the model, tokens, lexicon, and vocoder exist. | off | no. Piper already speaks. Auto-switching the live mouth was left off. | Matcha and vocos weights Apache-2.0, permissive (see `horbm-poc/CREDITS.md`). Same sherpa code. |
| stub_mouth | `optional.rs:197` | Tone, not speech. | `--mouth stub`. | off | no. | In-tree code, no weights. |
| chimera | `main.rs:143`, `optional.rs:206` | Physical mouth in the duplex crate. | The 7881 binary rejects it (`duplex mouth is piper or matcha`). | off | no for this server. The poc binary still has it. | `s1-chimera` and chimera 0.2.1 MIT, permissive. No weights (`horbm-poc/CREDITS.md`). |
| native_mouth | `mouth.rs:284`, `optional.rs:376` | Turn text on the socket, no PCM. | `GALION_MOUTH=native` (also `horbm` or `text`) on the half-duplex path. Duplex keeps its audio mouth. | off | no. Live voice needs PCM. | No model. |
| piper_feature | `local-server/Cargo.toml:22`, `optional.rs:212` | Half-duplex CPU mouth linked as `galion-tts-piper`. | Cargo `--features piper`. | off | no for duplex. Duplex uses sherpa Piper, not this feature. | Crate MIT. The feature is off in the default build. |
| s711_clone | `mouth.rs:9`, `optional.rs:400` | Chatterbox clone. | Half-duplex only, and only with a local wav, a local checkpoint, and `GALION_VOICE_DEVICE=cuda`. Duplex does not select it. | off | no. CPU only; the code refuses CPU as not real-time. | This crate MIT, permissive. Upstream Chatterbox code MIT, permissive (`docs/galion-voice-v2/CLONE-WEIGHTS.md`). Weights are Resemble AI safetensors; that paragraph does not state a weights license. |
| silero_vad | `live.rs:1511`, `optional.rs:425` | Child VAD for the half-duplex path. | `GALION_VAD_BIN` points at a file, and the process is half-duplex. | off. Duplex ends the turn itself. | no on the duplex clock. Wiring it into the 80 ms tick would be a different end-of-turn. | In-process Silero v5 code and model are MIT, permissive (`voice-stack/vad/README.md`). The child binary's license is whatever that file is. |
| learn | `host.rs:127`, `dev.env:5`, `optional.rs:223` | May store a learn pack. | `GALION_HORBM_LEARN=grant`, or unset inside `--profile dev`. | off (deny) | no. Consent stays deny. It does not edit knowledge cards. | No model. |
| remember | `host.rs:133`, `optional.rs:228` | Retrieval memory. | `GALION_HORBM_REMEMBER=grant`, or unset inside the dev profile. | off (deny) | no. Same consent reason. | No model. |
| dev_profile | `main.rs:96`, `optional.rs:233` | Loads `dev.env`, which grants learn and remember when those vars are unset. | `GALION_HORBM_PROFILE=dev` or `--profile dev`. | off | no. It would grant memory. | No model. |
| require_session | `main.rs:124`, `optional.rs:242` | Rejects calls without a session token. | `GALION_REQUIRE_SESSION=1`. | off | no. Loopback already binds `127.0.0.1`. Forcing it changes the page. | No model. |
| voice_ref | `server.rs` `RefState::from_env`, `optional.rs:251` | Reference wav used by the clone selector. | `GALION_VOICE_REF` (deprecated alias `GALION_SAMANTHA_REF`) is an existing file. | off (`unset`) | no on duplex. | The wav is the operator's file. Not a model weight. |
| eot_silence | `optional.rs:79`, `optional.rs:256` | Sentence pause on the duplex clock. | Always on. `GALION_EOT_SILENCE_MS` overrides the number (default 640, clamped 480–720, snapped to 80 ms). | on, 640 ms | yes. It is the pause that closes a sentence. | No model. |
| knowledge | `brain.rs:357`, `optional.rs:447` | Card directory the brain already reads. | `GALION_HORBM_KNOWLEDGE`, else the first existing fallback directory. This change does not write cards. | on if a directory exists, including the example card dir. | yes. Cards are the answer path. The directory is only reported. | Cards are the owner's files. This crate does not license them. |

## Also in this area, already decided, not a separate health row

| Part | File:line | Note | Useful? |
|---|---|---|---|
| Ear `reset` / `finish_utterance` | `duplex_mode.rs:48` and `:55` | The wrapper now forwards both to Vosk. The trait defaults were no-ops, so a shared recognizer kept the previous line. | yes. Wired. Not optional. |
| Browser echo cancellation | `ui/duplex.html` getUserMedia and `ui/index.html:816` | Off, so playback does not duck the mic. | yes. Wired with the Talk button merge. |
| `PREVIEW_ONLY` | `ui/index.html:246` | The constant is `false`. The HTML comment above still says it is the default. Live voice is already on. | already on. Left the constant alone. |
| Talk button | `ui/index.html` `id="talk"`, `ui/duplex.html` | Toggles the mic. Space does the same. | already on, from `cursor/galion-one-talk-button`. |

## Seen elsewhere, not edited

| Part | File:line | Why it was left |
|---|---|---|
| Duplex poc `--mouth` default matcha | `horbm-poc/s3-duplex/src/main.rs` (`matcha is the default`) | That binary is not 7881. The server default stays piper. |
| `GALION_SILERO_VAD` in-process model | `voice-stack/vad/README.md:80` | Not called by the duplex tick. |
| `m2-expressive` `fallback-osc` | `horbm-poc/m2-expressive/Cargo.toml:14` | Noise/sine gestures. The server mouth is Piper. Compile still needs `horbm-poc/m2-expressive/fetch.sh` because that crate's build script requires the FARGAN tables (BSD-3-Clause, permissive). |
| `GALION_VOSK_THREADS` | `voice-stack/asr/src/paths.rs:129` | Half-duplex asr worker. Duplex opens libvosk itself. |
| Clone weight fetch | `scripts/clone/fetch-clone-weights.sh:30` | Refuses to run unless `GALION_CLONE_FETCH=1`. CUDA clone stays off. |

`horbm-poc/scripts/fetch-all-optional.sh` downloads the small Vosk model, libvosk, and the Piper voice into gitignored paths. `FETCH_MATCHA=1` and `FETCH_LGRAPH=1` are extra. It does not download the research dialogues.
