# Duplex on 7881

`samantha-local` listens on `127.0.0.1:7881` and runs the duplex loop.
`--half-duplex` is the previous path. Nothing else is bound, and nothing
listens until this process starts. The laptop does the swap. Do not start
a second copy on 7881 while one is already running.

The mouth is Piper unless `GALION_DUPLEX_MOUTH` or `--mouth` is `matcha`
or `stub`. The brain is `HorbmMind::turn_heard`. A short line with a
strong pack hit speaks that reply. Otherwise a confident knowledge card
speaks. Otherwise a weaker pack hit. A miss is exactly `I don't know.`
The prefix index is optional. Its next-word text is a draft query and
is never spoken.

Build this binary with rustc 1.100.1. The duplex crate pulls CHIMERA,
which is edition 2024. rustc 1.85 cannot compile it.

## Fetch

Weights and the prefix index stay outside git.

```sh
export RUSTUP_HOME=/opt/galion/rustup
export PATH="$RUSTUP_HOME/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH"
cd /mnt/g/galion/work
export HORBM_DATA=/mnt/g/galion/work/horbm-poc/data
sh horbm-poc/m1-mouth/scripts/fetch-voice.sh
# matcha only if you pass --mouth matcha:
# sh horbm-poc/m1-mouth/scripts/fetch-matcha.sh
```

`GALION_VOSK_MODEL` is the Vosk small-en directory already on the laptop
(`am/final.mdl` and `conf/model.conf`). That small model stays the
default. When the variable is unset, samantha-local uses a complete
small model it finds under `weights/asr` or `horbm-poc/data/asr`, and
uses `vosk-model-en-us-0.22-lgraph` only when the small model is not
there. An optional bigger CPU model is `vosk-model-en-us-0.22-lgraph`
(weights Apache-2.0, permissive; libvosk code Apache-2.0, permissive).
Fetch it with `sh horbm-poc/scripts/fetch-vosk-lgraph.sh` and point
`GALION_VOSK_MODEL` at the printed directory. Unset it to keep the small
model. `GALION_PREFIX_INDEX` is
`/mnt/g/galion/work/horbm-prefix/index/prefix.fst` when that file is
present. Unset, the server loads `prefix.fst` from that directory or
from `voice-stack/horbm-prefix/index` when the file is already there.
If it is missing, the server logs `prefix-index: off` and still runs.

`GALION_EOT_SILENCE_MS` is the sentence pause (default 640, rounded to
80 ms, clamped to 480–720). A flat line waits that long. A rise or a
fall still yields at 80 or 160 ms. `?eot=` on the Galion One page is the
same pause for the on-device cut.

`GALION_CONVO_REPLIES` points at the same index directory (or at
`replies.fst` / `replies.pack`). Unset, the server loads that directory
when both `replies.fst` and `replies.pack` are already there. Otherwise
it logs `convo-replies: off`. The reply files are built on the laptop
and are not in git. `GET /health` field `optional` lists each part as
`on` or `off` with the reason.

```sh
export RUSTUP_HOME=/opt/galion/rustup
export PATH="$RUSTUP_HOME/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH"
cd /mnt/g/galion/work
cargo run --release --manifest-path voice-stack/Cargo.toml -p horbm-prefix --bin build-replies -- \
  /mnt/g/galion/research-data/dialogue \
  /mnt/g/galion/work/horbm-prefix/index
```

Exit 0 means `replies.fst` and `replies.pack` were written. Exit 1 means
extract or the build failed. Do not commit those files.

## Test server

Do not start a second process on 7881 while the live one is up.
`sh horbm-poc/scripts/run-turn-test.sh` binds `127.0.0.1:7882`. It
refuses port 7881. `POST /v1/turn` resets the shared recognizer at the
start and end of each take. `POST /v1/mic` is a level and has no
recognizer. The duplex page does not ask the browser to cancel echo.

## Run

```sh
export RUSTUP_HOME=/opt/galion/rustup
export PATH="$RUSTUP_HOME/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH"
export GALION_HORBM_KNOWLEDGE=/mnt/g/galion/horbm/knowledge
export GALION_VOSK_MODEL=/path/to/vosk-model-small-en-us-0.15
export GALION_PREFIX_INDEX=/mnt/g/galion/work/horbm-prefix/index/prefix.fst
export GALION_CONVO_REPLIES=/mnt/g/galion/work/horbm-prefix/index
export HORBM_DATA=/mnt/g/galion/work/horbm-poc/data
cd /mnt/g/galion/work
sh horbm-poc/scripts/run-duplex.sh 7882
```

Use port 7882 here. Do not restart the process already on 7881.
`run-duplex.sh` takes a port argument. Its default is 7881.
`sh horbm-poc/scripts/run-duplex.sh 7882 --half-duplex` is the old path
on the test port.
Exit 0 means the process was stopped with Ctrl-C. Exit 1 means the
toolchain, an env var, or the build failed, or the server returned an error.

`GET http://127.0.0.1:7882/health` includes `"duplex": true` or `false`,
`"prefix_index": "on"` or `"off"`, and `"convo_replies": "on"` or `"off"`
with `"convo_replies_count"`.

## Smoke, before the mic

Use a local 16-bit WAV. The script does not commit it. It prints
`first_audio_ms`, `gap_ms`, and `barge_ms`. A missing event is
`not measured`. Those three values are the duplex log, not a new timer.
The script stops on `reply_done`, on `barge_in` when `--barge` is set, or
after 15 seconds. It does not wait for the socket to go quiet.

```sh
python3 horbm-poc/scripts/smoke-duplex.py /path/to/utterance.wav --port 7881
python3 horbm-poc/scripts/smoke-duplex.py /path/to/utterance.wav --port 7881 --barge /path/to/barge.wav
```

Exit codes:

| Code | Meaning |
|---|---|
| 0 | The socket took the wav and the three fields were printed. |
| 1 | Could not connect, or the websocket handshake failed. |
| 2 | The wav could not be read. |
| 3 | `--barge` was set and no `barge_in` event arrived. |

Pass bar, read from that printout: `first_audio_ms` < 200, `gap_ms` < 300,
`barge_ms` ≤ 160. RTF and chunk p95 are not measured by this script.

## Mic

Open `http://127.0.0.1:7881/` in the Windows browser. Allow the mic.
Tap the dot.

1. Say "the kettle is on the hob". The dot goes listening, then thinking, then speaking.
2. Ask something the cards do not cover. The reply is exactly `I don't know.`
3. Talk over the reply. The dot returns to listening and the audio stops. The server cancel is the `barge_in` event, `stop_ms` ≤ 160.
