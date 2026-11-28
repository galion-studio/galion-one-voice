# S3 duplex loop

CPU cascade that shares one 80 ms clock between the ear and the mouth.
S1 (`s1-chimera`) and S2 (`s2-speak`) are not linked. The mouth is a stub
that implements `Mouth::speak_chunk`. A miss is exactly `I don't know.`
No GPU, no socket, no Ollama, no GitHub Actions.

This file is the research, the plan, what was built, and how to measure it.
The numbers at the bottom were measured on the agent VM. They are hints.
The gate that counts is the laptop command below.

## 1. Research

Clocks and rules already in this repo, copied as constants and branches,
not as a crate dependency (this folder is its own workspace):

| Rule | Where | Value |
|---|---|---|
| Frame | `galion-conductor` `clock.rs`, `horbm-duplex` | 80 ms, 16 kHz, 1280 samples |
| Duck | `DUCK_MS` | 80 ms, output halved |
| Barge stop | `horbm-duplex` `report.rs` `barge_ms` | 160 ms |
| Barge lock | `BARGE_IN_MAX_MS` / `PAUSE_MS` | 200 ms |
| End of turn | `crates/horbm-ear/eot.toml` | yield 80, mild 160, hold 720 |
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

The body, when S1 lands, is CHIMERA
([chimera-vocal-synth](https://github.com/jamesondh/chimera-vocal-synth), MIT).
This crate does not vendor it.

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
   words heard so far, or there is no guess. The first clause (at most two
   words) is rendered and stored. It is not played yet.
5. End of turn uses the `eot.toml` branches. Strong fall or a rise yields
   at 80 ms of pause. A mild fall yields at 160 ms and the 80 ms frame is
   the nod (`mm-hm` at rest). An unfinished word or a filler holds until
   720 ms. A flat contour holds until 720 ms.
6. On yield, confirm with the covering lookup. If the stored guess is that
   card, play the stored chunk. If not, cancel and render the confirmed
   line, or `I don't know.` The gap is the pause the ear had to hear:
   frame-start of the answer minus frame-start of the last voiced frame.

`Mouth::speak_chunk` is the plug. `index` 0 starts an utterance. A
`Backchannel` chunk must not move S2's articulator. `cancel` drops that
state. The stub tones speech at peak 4000 and nods at peak ≤ 110.

JSONL events for the 7881 panel: `partial`, `guess`, `eot`, `speak_start`,
`backchannel`, `barge_in`. Each line has `t_ms`.

## 3. What was built

`horbm-poc/` is its own Cargo workspace. It is not a member of the root
workspace.

```
horbm-poc/s3-duplex/
  src/lib.rs          clocks
  src/mouth.rs        trait + stub
  src/prosody.rs      energy, pitch
  src/eot.rs          eot.toml branches
  src/backchannel.rs  nods and the lexicon
  src/prefix.rs       English trie + covering confirm
  src/partials.rs     scripted partials
  src/vosk.rs         dlopen libvosk, optional
  src/duplex.rs       the tick and the JSONL
  src/wav.rs          read a path, never commit it
  src/measure.rs      the scripted gate
  src/main.rs         --measure, --wav, --mic
```

Binary: `horbm-duplex-poc`. One thread. Before Vosk loads, `OMP_NUM_THREADS`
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

Ten finished turns (strong fall, mild fall, question rise):

- Response gap is speech-end to `speak_start` (the answer's first chunk).
  Nearest rank. Strong and rise are 80 ms. Mild is 160 ms, because the
  first quiet frame is the nod and the yield waits for `mild_pause_ms`.
- First mouth audio on a mild turn is that nod, so the first-audio gap is
  80 ms. Reported separately.
- A flat contour is not in the percentile. It yields at `hold_pause_ms`
  (720). That number is the ear's hold, measured on this loop.
- Barge: `wait stop` over the kettle remainder. Stop at 160 ms, and that
  frame is silent. `yeah` during the same remainder does not stop it.
- Nods land 80 ms after the last voiced frame, once per 4800 ms.
- Loop RTF is tick wall time divided by input audio duration. The tone
  generator is not included. The loop is one thread.

PASS = loop RTF < 1, response-gap p50 < 300 ms, every barge stop ≤ 160 ms.

### VM hint (not the laptop gate)

`cargo run --release -- --measure` on this VM, one run:

| Field | Value |
|---|---|
| `model name` | `Intel(R) Xeon(R) Processor` |
| `vendor_id` | `GenuineIntel` |
| `cpu MHz` | `2400.000` (both lines are `/proc/cpuinfo`; the model string is the hypervisor's generic label) |
| logical cpus | 4 |
| loop threads | 1 |
| OMP / OpenBLAS cap | 2 |
| audio | 21120 ms |
| tick wall | 4.341 ms |
| RTF | 0.0002 |
| response n | 10 |
| response gap p50 / p95 | 80 / 160 ms |
| first mouth p50 / p95 | 80 / 80 ms |
| content gaps | 80 × 6, 160 × 4 |
| barge stop | 160 ms |
| backchannel after voiced | 80 ms (5 nods) |
| flat hold | 720 ms |
| verdict | PASS |

A second release run of the same test printed tick wall 3.860 ms and RTF
0.0002. Same gaps. Debug `cargo test` also passed the gate on this VM
(RTF well under 1). Do not treat any of these as the laptop result.

## 5. Laptop commands

Ubuntu WSL, from the workspace directory. No GitHub Actions. The real gate
is the second command. It prints `pass=true` or exits 1.

```bash
cd /mnt/g/galion/work/horbm-poc
cargo test --release -- --nocapture
cargo run --release -- --measure
```

Offline WAV (the file stays where you point; do not commit it). Partials
are JSONL lines `{"t_ms":0,"text":"where"}`.

```bash
cd /mnt/g/galion/work/horbm-poc
cargo run --release -- --wav /tmp/user.wav --partials /tmp/partials.jsonl --log /tmp/duplex.jsonl
```

Live mic, streaming Vosk, only when `arecord` and a local model are present.
Libvosk is dlopened, not linked. No GPU init. Use the model directory from
`docs/asr/VOSK.md` (`am/final.mdl` and `conf/model.conf`). `--vosk-lib` can
be omitted when `libvosk.so` is already on the loader path; otherwise pass
`GALION_VOSK_LIB`.

```bash
cd /mnt/g/galion/work/horbm-poc
cargo run --release -- --mic \
  --vosk-model "$GALION_VOSK_MODEL" \
  --vosk-lib "$GALION_VOSK_LIB" \
  --log /tmp/duplex.jsonl
```

If the model is missing the process exits and does not invent a transcript.
If `arecord` is missing, `--mic` exits and does not open a port.
