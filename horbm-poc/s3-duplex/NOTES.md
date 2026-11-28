# S3 duplex loop

CPU cascade that shares one 80 ms clock between the ear and the mouth.
S1, S2, the Matcha/Piper mouth, and the expressive gestures are in this
workspace. `--mouth matcha` is the default. `--mouth piper` is the same
sherpa worker. `--mouth chimera` keeps the physical mouth. `--mouth stub`
and `--stub-mouth` keep the tone. A nod is an m2 gesture, and each frame's
F0 is written to `VoiceSource.f0`. A miss is exactly `I don't know.`
No GPU, no socket, no paid API, no GitHub Actions. R3 was not timed on the
cloud VM. The laptop commands are the gate.

This file is the research, the plan, what was built, and how to measure it.
The table under "VM hint" was measured on the agent VM against the old
80 / 160 / 720 pause. It is not the current rule, and it is not the laptop
gate. A finished line now yields at 240 ms. A filler holds at 640 ms.
Those two have not been measured in this file.

## 1. Research

Clocks and rules already in this repo, copied as constants and branches,
not as a crate dependency (this folder is its own workspace):

| Rule | Where | Value |
|---|---|---|
| Frame | `galion-conductor` `clock.rs`, `horbm-duplex` | 80 ms, 16 kHz, 1280 samples |
| Duck | `DUCK_MS` | 80 ms, output halved |
| Barge stop | `horbm-duplex` `report.rs` `barge_ms` | 160 ms |
| Barge lock | `BARGE_IN_MAX_MS` / `PAUSE_MS` | 200 ms |
| End of turn | `s3-duplex` `eot.rs` | finished line 240 ms; filler or unfinished word 640 ms; `GALION_EOT_SILENCE_MS` moves only the finished pause, snapped to 80 ms, clamped 160–720 |
| Nod | `horbm-voice` `backchannel.rs` | mm-hm / yeah / right / breath-laugh, gap 4800 ms |
| Listed nod does not cancel | `galion-conductor` `lexicon.rs` | yeah, mm-hm, right, … |
| Card confirm | `horbm` `cards.rs` + `rank.rs` | cover every content token, `RANK_MARGIN` 2 |
| Miss | `horbm` `UNKNOWN_REPLY`, fixture `clauses.json` | `I don't know.` |
| First clause | `horbm-brain` `split_clause` | at most two words, unless atomic |
| Vosk | `crates/galion-asr-vosk` dlopen | partial each frame, no `vosk_gpu_init` |

`prefix_hook` is not in `origin/main` (searched). The prefix piece is an
in-memory English word trie. It is the prefix automaton an FST would be.
It is not written to disk, and it is not Vosk's `graph/HCLr.fst`.

Cascades that already feel full-duplex, and the idea taken from each:

- A cascade is half-duplex unless every stage can be cancelled and the
  player does not hold seconds of audio. Pipecat's interruption is a
  frame that clears the queues; default chunks are about 40 ms, so at
  most one chunk is already in flight.
  [The voice cascade and its latency budget](https://book.rockyshi.dev/streaming-speech/chapters/18-the-voice-cascade/)
- A backchannel ("mm-hm") is not a floor take. Pipecat's detector is a
  small net on 40 ms chunks; this loop does not load that weight. It uses
  the existing word list and the ear's clause-fall slot.
  [Pipecat backchannel detector](https://huggingface.co/pipecat-ai/backchannel-detector)
- LiveKit's adaptive interruption treats "uh-huh" / "okay" / "right" as
  not a barge. Same split, done here with the conductor lexicon, not their
  cloud model.
  [Adaptive interruption handling](https://docs.livekit.io/agents/logic/turns/adaptive-interruption-handling/)
- `nabaruns/backchannel` is a swappable ASR/LLM/TTS loop with barge-in
  around 200 ms and one event stream. This loop uses the tighter 160 ms
  stop already locked in `horbm-duplex`, and the same shape: one event
  log, mouth behind a trait.
  [backchannel](https://github.com/nabaruns/backchannel)

The body is CHIMERA
([chimera-vocal-synth](https://github.com/jamesondh/chimera-vocal-synth), MIT,
pinned `68b4bc7b`). This crate does not vendor it. Matcha and Piper speak
through sherpa-onnx (`m1-mouth`, Apache-2.0). The nod is `m2-expressive`.
`ChunkKind::Backchannel` does not enter the speech mouth.

## 2. Plan

One 80 ms tick does both bands:

1. If silence was armed, the mouth is cancelled on this frame. That is the
   barge stop, 160 ms after the interrupting word started, inside the
   200 ms lock. A listed backchannel does not arm it. Overlap of 80 ms
   ducks the chunk (halves it).
2. Energy and a decimated autocorrelation pitch. Speaking rate while voiced
   is a constant 3 Hz so a pace drop is not invented from the tone.
   Production pitch is YIN in `horbm-ear`. This estimator is only here so
   the loop has no extra crate.
3. Streaming partial for this frame. Scripted cues in the test. Libvosk
   when `--vosk-model` is set. Empty if neither is set: no invented line.
4. Prefix guess while the user still holds the floor. One card owns the
   words heard so far, or there is no guess. CHIMERA and the stub render
   the first two words and store that frame. Matcha and Piper render the
   first clause (comma or phrase boundary, about 3 to 5 words) on the
   sherpa worker and store whatever frame is already ready. It is not
   played yet.
5. End of turn. A finished line yields after 240 ms of quiet (three 80 ms
   frames). Finished means a strong fall, a mild fall, a question rise, a
   flat contour, or too few pitch frames. A filler (`um`, `uh`, `hmm`) or
   an unfinished word (`and`, `the`) holds until 640 ms. `you` at the end
   of a longer line (`how are you`) is finished. A lone `you` still holds.
   `GALION_EOT_SILENCE_MS` moves only the finished pause: round to the 80 ms
   frame, then clamp to 160–720. The filler hold does not move. The nod
   slot is a mild fall on the first quiet frame, and the live tick does not
   play it unless `GALION_BACKCHANNEL` is `1`, `true`, `on`, or `yes`.
   Unset is off.
6. On yield, confirm with the covering lookup. If the stored guess is that
   card, play the stored chunk. If not, cancel and render the confirmed
   line, or `I don't know.` The gap is the pause the ear had to hear:
   frame-start of the answer minus frame-start of the last voiced frame.

`Mouth::speak_chunk` is the plug. `index` 0 starts an utterance. A
`Backchannel` chunk is an m2 gesture (breath, laugh, sigh, mm-hm). The
speech mouth is not moved. Each gesture frame's F0 goes to `VoiceSource.f0`,
so a sigh falls and mm-hm rises across the gesture. Quiet hold ticks pull
the rest of that gesture. A yield drops it and speaks. `cancel` drops the
speech and the gesture. The stub, behind `--stub-mouth`, still tones speech
at peak 4000 and nods at peak ≤ 110.

CHIMERA speech is `Speaker::start_at` / `next_chunk` in `s2-speak`, at
16 kHz (1280 samples), lead 0 so the word is inside the first 80 ms. The
offline `s2-say` path stays at 48 kHz with the 50 ms chimera-cli lead.
`--mouth matcha` is the default. `--dict` loads CMUdict for CHIMERA; without
it that mouth uses letter-to-sound. Matcha and Piper use the fetched lexicon.

JSONL events: `partial`, `guess`, `eot`, `speak_start`, `first_audio`,
`backchannel`, `barge_in`. Each line has `t_ms`. `speak_start` has `mouth`.
`first_audio` has `first_audio_ms`.

## 3. What was built

`horbm-poc/` is its own Cargo workspace. It is not a member of the root
workspace.

```
horbm-poc/s3-duplex/
  src/lib.rs            clocks
  src/mouth.rs          trait, stub, Box<dyn Mouth>
  src/chimera_mouth.rs  s2 text path, kept for --mouth chimera
  src/neural.rs         Matcha/Piper worker, tick only copies
  src/live.rs           speech mouth plus the m2 nod
  src/select.rs         --mouth matcha|piper|chimera|stub
  src/prosody.rs        energy, pitch
  src/eot.rs            finished 240 ms, filler 640 ms
  src/backchannel.rs    nods and the lexicon
  src/prefix.rs         English trie + covering confirm
  src/partials.rs       scripted partials
  src/vosk.rs           dlopen libvosk, optional
  src/duplex.rs         the tick and the JSONL
  src/wav.rs            read or write a path, never commit it
  src/measure.rs        the scripted gate
  src/main.rs           --measure, --wav, --out, --mic
```

Binary: `horbm-duplex-poc`. The ear loop is one thread. Matcha and Piper add one sherpa worker. Before Vosk loads, `OMP_NUM_THREADS`
and `OPENBLAS_NUM_THREADS` are set to 2. `--mic` runs `arecord` on the
default device or exits with an error. Nothing binds a port.

The spoken fixture is the two lines in
`horbm/crates/horbm-brain/fixtures/clauses.json`:

- `where is the kettle` → `The kettle is on the hob.` (first clause `The kettle`)
- `are you here` → `Right here.`
- anything else that does not cover → `I don't know.`

## 4. Test

Synthetic tones, generated in the test, not a file. The transcript is the
script, revealed a word at a time, so the guess happens while the tone is
still going. Pitch and energy are estimated from those samples.

Ten finished turns (strong fall, mild fall, question rise, and a flat line):

- Response gap is speech-end to `speak_start` (the answer's first chunk).
  A finished line, including a flat contour, yields at 240 ms. That is
  three quiet frames. `GALION_EOT_SILENCE_MS` can move it. Unset, this
  gate expects 240 on every one of those turns.
- A filler or an unfinished word holds until 640 ms. This scripted gate
  does not time that hold. It is not measured here.
- Wall-clock first audio is not what this loop decides. The script checks
  that the first audible speech is not before the 240 ms pause. A live
  first-audio time under 200 ms is the product bar, read on the laptop
  page. It is not measured in this file.
- Barge: `wait stop` over the kettle remainder. Stop at 160 ms, and that
  frame is silent. `yeah` during the same remainder does not stop it.
- Nods stay off on the live tick unless `GALION_BACKCHANNEL` is on. The
  measure asserts that no nod event was played.
- Loop RTF is tick wall time divided by input audio duration. The tone
  generator is not included. The loop is one thread.

The scripted gate passes when loop RTF < 1, mouth-tick p95 < 80 ms, every
content gap is 240 ms, the flat gap is 240 ms, and every barge stop is
≤ 160 ms. Response-gap p50 on that set is 240, which is under 300. The
0.3 RTF figure is a target. The gate is RTF < 1. Laptop wall-clock first
audio is not measured here.

### VM hint (not the laptop gate)

This table is the previous 80 / 160 / 720 schedule, one VM run, not the
current 240 / 640 rule. Do not read it as the laptop result, and do not
read the gaps as what `--measure` expects now.

`cargo run --release -p horbm-duplex-poc -- --measure` on this VM, one run,
CHIMERA mouth, no dictionary. Mouth-tick times are the ticks that called
`speak_chunk` (guess, nod, or speech). Idle ear ticks are not in that p95.

| Field | Value |
|---|---|
| `model name` | `Intel(R) Xeon(R) Processor` |
| `vendor_id` | `GenuineIntel` |
| `cpu MHz` | `2400.000` (both lines are `/proc/cpuinfo`; the model string is the hypervisor's generic label) |
| logical cpus | 4 |
| loop threads | 1 |
| OMP / OpenBLAS cap | 2 |
| rustc | 1.100.1 (20ddd0171 2026-11-25) |
| audio | 21120 ms |
| tick wall | 280.064 ms |
| RTF | 0.0133 |
| mouth ticks | 33 |
| mouth p50 / p95 / max | 7.874 / 11.196 / 12.213 ms |
| response n | 10 |
| response gap p50 / p95 | 80 / 160 ms |
| first mouth p50 / p95 | 80 / 80 ms |
| content gaps | 80 × 6, 160 × 4 |
| barge stop | 160 ms |
| backchannel after voiced | 80 ms (5 nods) |
| flat hold | 720 ms |
| verdict | PASS |

The release integration test on the same VM, still the old pause, printed
tick wall 270.983 ms, RTF 0.0128, mouth p95 8.857 ms, mouth max 8.857 ms.
Same old gaps, same barge, same nods, `pass=true`. Do not treat either as
the laptop result. The current 240 / 640 schedule is not measured here.

One file run, not part of the gate. Input `/tmp/user-kettle.wav` (0.96 s,
16 kHz, eight falling tones then silence) and scripted partials for
`where is the kettle`. Output `/tmp/samantha.wav` (not committed): 43520
samples, 2.72 s, 16 kHz mono, peak 14109, whole-file RMS 1940.3, first
non-zero sample at 0.646 s, last at 2.506 s. The log said
`speak_start` text `The kettle`, `gap_ms` 80 on that old pause. `--mouth piper --measure`
exited 1 because Piper was not linked yet. It is linked now.

## 5. Laptop commands

Ubuntu WSL, repo at `/mnt/g/galion/work/`. No GitHub Actions. Nothing binds
a port. Nothing listens unless you pass `--mic`.

Fetch first. The files land in `horbm-poc/data/` and `s2-speak/data/`, which
are gitignored. Do not commit them.

```bash
cd /mnt/g/galion/work/horbm-poc
bash m1-mouth/scripts/fetch-voice.sh
bash m1-mouth/scripts/fetch-matcha.sh
bash m1-mouth/scripts/fetch-asr.sh
bash s2-speak/scripts/fetch-dict.sh
bash m2-expressive/fetch.sh
```

Exit 0 means the files are on disk. Any other status means the download
failed and nothing was measured.

Logic, then the gate. `cargo test` compiles and runs the unit tests, including
the CHIMERA integration gate. `--measure` is one mouth at a time. Matcha is
the default.

```bash
cd /mnt/g/galion/work/horbm-poc
cargo test --release -- --nocapture
cargo run --release -p horbm-duplex-poc -- --measure
cargo run --release -p horbm-duplex-poc -- --measure --mouth piper
cargo run --release -p horbm-duplex-poc -- --measure --mouth chimera
cargo run --release -p horbm-duplex-poc -- --measure --mouth stub
```

Exit codes:

- `cargo test`: 0 means the tests passed. 101 means a test failed.
- `--measure`: 0 means the gate passed (`pass=true`). 1 means the gate missed, the voice files are missing, or the arguments are wrong. A missing voice is not a measured miss; the process prints the missing path and exits before the trials.

Matcha and Piper split the reply at the first comma or phrase boundary
(about 3 to 5 words, not 2) and synthesize the next clause on a worker
thread while the first clause plays. The 80 ms tick only copies a frame.
CHIMERA and the stub still speak the two-word first piece.

The JSONL line for a reply carries `mouth`. A later or same-tick
`first_audio` line carries `first_audio_ms`, the wall time from the speech
request to the first audible samples. That number is not measured in this
file.

WAV run, Matcha, then the word error of that file. Partials are JSONL
`{"t_ms":0,"text":"where"}`. Do not commit the wavs.

```bash
cd /mnt/g/galion/work/horbm-poc
printf '%s\n' \
  '{"t_ms":0,"text":"where"}' \
  '{"t_ms":160,"text":"where is"}' \
  '{"t_ms":320,"text":"where is the"}' \
  '{"t_ms":480,"text":"where is the kettle"}' \
  > /tmp/partials.jsonl
cargo run --release -p horbm-duplex-poc -- \
  --mouth matcha \
  --wav /tmp/user.wav \
  --partials /tmp/partials.jsonl \
  --dict s2-speak/data/cmudict.txt.gz \
  --out /tmp/samantha.wav \
  --log /tmp/duplex.jsonl
bash m1-mouth/scripts/wer.sh /tmp/samantha.wav "The kettle is on the hob."
```

`--wav` exit 0 means the file was written. Exit 1 means a missing input,
a missing voice, or a bad argument. `wer.sh` exit 0 means it printed the
JSON score. Exit 1 means the Vosk model or the wav was missing (`wer` is
null, not measured). Exit 2 means the arguments were wrong. The same
`wer.sh BENCH_DIR` form still scores an `m1-say --bench` directory.

`--dict` is optional. Without it, CHIMERA uses letter-to-sound. Matcha and
Piper use the lexicon from the fetch scripts, not CMUdict.

The tone mouth:

```bash
cd /mnt/g/galion/work/horbm-poc
cargo run --release -p horbm-duplex-poc -- --measure --stub-mouth
```

Live mic, streaming Vosk, only when `arecord` and a local model are present.
Libvosk is dlopened, not linked. No GPU init. Use the model directory from
`docs/asr/VOSK.md` (`am/final.mdl` and `conf/model.conf`). `--vosk-lib` can
be omitted when `libvosk.so` is already on the loader path; otherwise pass
`GALION_VOSK_LIB`.

```bash
cd /mnt/g/galion/work/horbm-poc
cargo run --release -p horbm-duplex-poc -- --mic \
  --vosk-model "$GALION_VOSK_MODEL" \
  --vosk-lib "$GALION_VOSK_LIB" \
  --log /tmp/duplex.jsonl
```

If the model is missing the process exits and does not invent a transcript.
If `arecord` is missing, `--mic` exits and does not open a port.
