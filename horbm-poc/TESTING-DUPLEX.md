# Duplex on the laptop

`samantha-local` listens on `127.0.0.1` only. The live service is port
7881. A test deploy uses 7882 and does not touch 7881. Nothing listens
until a start script or `run-duplex.sh` is run.

The mouth is Piper unless `GALION_DUPLEX_MOUTH` or `--mouth` is `matcha`
or `stub`. The brain is `HorbmMind::turn_heard`. An exact phrasebook line
speaks first. Otherwise a confident knowledge card speaks. Otherwise the
reply is exactly `I don't know.` The prefix index is optional. Its
next-word text is a draft query and is never spoken. `GALION_CONVO_REPLIES`
is ignored. `replies.fst` and `replies.pack` are not loaded and are not
spoken.

Build this binary with rustc 1.100.1. The duplex crate pulls CHIMERA,
which is edition 2024. rustc 1.85 cannot compile it.

## End of turn

`GALION_EOT_SILENCE_MS` is the finished-line pause. Default 240 ms (three
80 ms frames). The value is rounded to the 80 ms frame and clamped to
160–720. A finished line yields at that pause. Finished means a fall, a
rise, a flat contour, or too few pitch frames.

A filler (`um`, `uh`, `hmm`, …) or an unfinished word (`and`, `the`, …)
holds until 640 ms. That hold does not move. `you` at the end of a longer
line (`how are you`) is finished. A lone `you` still holds.

Nods stay off unless `GALION_BACKCHANNEL` is `1`, `true`, `on`, or `yes`.

The Galion One page uses this server pause while `GET /health` does not
say `"duplex": false`. The page's `?eot=` number is only the fallback
on-device cut, used when duplex is off. That fallback accepts 400–800 and
otherwise waits 640 ms. It is not `GALION_EOT_SILENCE_MS`.

Browser echo cancellation is off on `/`, `/duplex`, and `/dot`.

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

`GALION_HORBM_KNOWLEDGE` is the card directory. The server reads it. It
does not write cards.

## Release deploy

`scripts/laptop/deploy.sh` builds `release --locked --features piper` for
one commit (default `origin/main`) into
`/home/galion/galion-deploy/linux-<port>-<shortsha>`. It keeps
`GALION_HORBM_KNOWLEDGE` and the literal settings in the current
`start-samantha-linux.sh`. It starts `127.0.0.1:<port>`, waits for
`/health`, and posts five typed lines. Port 7881 is refused unless
`--live` is passed. `--live` backs up
`/home/galion/galion-deploy/start-samantha-linux.sh` with a UTC timestamp
and restores it if health or the smoke fails.
`scripts/laptop/rollback.sh` restores the newest backup, or `--backup FILE`.

The five lines are `hello` (any non-empty reply), `how are you` (`I'm here.`),
`what's your name` (`I'm Galion.`), `thanks` (`I'm here.`), and
`what is a kettle` (exactly `I don't know.`).

```sh
export RUSTUP_HOME=/opt/galion/rustup
export PATH="$RUSTUP_HOME/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH"
export GALION_HORBM_KNOWLEDGE=/mnt/g/galion/horbm/knowledge
cd /mnt/g/galion/work
bash scripts/laptop/deploy.sh
bash scripts/laptop/rollback.sh
```

`deploy.sh` exit codes: 0 health and smoke passed; 1 build, start, health,
or smoke failed (a live swap rolls back); 2 refused port or bad arguments;
3 the port is not samantha-local and was left alone; 4 live rollback failed.

`rollback.sh` exit codes: 0 health ok after the restore, or there was no
previous script and 7881 is stopped; 1 no backup or health failed; 2 bad
arguments; 3 7881 is not samantha-local and nothing was changed.

Do not point a test deploy at 7881. The plain command uses 7882.

## Foreground server

`sh horbm-poc/scripts/run-turn-test.sh` binds `127.0.0.1:7882`. It refuses
port 7881. `POST /v1/turn` resets the shared recognizer at the start and
end of each take. `POST /v1/mic` is a level and has no recognizer. The
duplex page does not ask the browser to cancel echo.

```sh
export RUSTUP_HOME=/opt/galion/rustup
export PATH="$RUSTUP_HOME/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH"
export GALION_HORBM_KNOWLEDGE=/mnt/g/galion/horbm/knowledge
export GALION_VOSK_MODEL=/path/to/vosk-model-small-en-us-0.15
export GALION_PREFIX_INDEX=/mnt/g/galion/work/horbm-prefix/index/prefix.fst
export HORBM_DATA=/mnt/g/galion/work/horbm-poc/data
cd /mnt/g/galion/work
sh horbm-poc/scripts/run-duplex.sh 7882
```

Use port 7882 here. Do not restart the process already on 7881.
`run-duplex.sh` takes a port argument. Its default is 7881.
`sh horbm-poc/scripts/run-duplex.sh 7882 --half-duplex` is the old path
on the test port. That build does not pass `--features piper`. The release
deploy does.
Exit 0 means the process was stopped with Ctrl-C. Exit 1 means the
toolchain, an env var, or the build failed, or the server returned an error.

`GET http://127.0.0.1:7882/health` includes `"duplex": true` or `false`,
`"prefix_index": "on"` or `"off"`, and `"convo_replies": "off"`.
`optional` lists `eot_silence` (the finished-line pause) and `barge_ear`.

## Smoke, before the mic

Use a local 16-bit WAV. The script does not commit it. It prints
`first_audio_ms`, `gap_ms`, and `barge_ms`. A missing event is
`not measured`. Those three values are the duplex log, not a new timer.
The script stops on `reply_done`, on `barge_in` when `--barge` is set, or
after 15 seconds. It does not wait for the socket to go quiet.

```sh
python3 horbm-poc/scripts/smoke-duplex.py /path/to/utterance.wav --port 7882
python3 horbm-poc/scripts/smoke-duplex.py /path/to/utterance.wav --port 7882 --barge /path/to/barge.wav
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
A missing field is not measured.

## Mic

Open `http://127.0.0.1:7882/` in the Windows browser. Allow the mic.
Tap once so the browser lets the page hear. Then talk. The owner page
for what to say is `docs/OWNER-TEST.md`.

1. Say "hello". The reply is a short greeting, not empty.
2. Ask "what's your name". The phrasebook reply is `I'm Galion.`
3. Ask something the cards and the phrasebook do not cover, such as "what is a kettle". The reply is exactly `I don't know.`
4. Talk over the reply. The dot returns to listening and the audio stops. The page log shows `heard stop`. The server cancel is the `barge_in` event. A missing `heard stop` is not measured.

The page log also shows `worker first audio`, `frame gap`, `heard gap`,
and `heard first audio`. Those are the stamps. `heard_gap_ms`,
`heard_first_audio_ms`, and `heard_stop_ms` are the browser stamps on the
socket.
