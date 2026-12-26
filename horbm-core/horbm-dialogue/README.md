# horbm-dialogue

Perpetual Open MIT License. © 2026 Galion Labs.

CPU dialogue-graph ranker. A store (FST, list, or any other candidate source) hands this crate reply strings. The ranker scores each one against the live user line and the last 8 turns, then returns one reply. There is no model, no network, and no file I/O.

This crate does not invent a sentence. An empty candidate list returns `None`. Dataset text is not in this tree.

## What it scores

| Part | What it measures |
|---|---|
| Continuity | Content-word overlap with the user's current turn, plus the previous 2 stored turns. The live turn weighs twice the older topic. |
| Novelty | Penalty when the candidate repeats a recent bot turn. An exact normalized repeat scores 0. |
| Pacing | Dead-end one-word replies (`ok`, `yes`) and walls of text lose. A mid-length line (4 to 22 words) scores well. An open follow-up hook (`?`, `want …?`, `what about`) adds more. |

Weights: continuity 45, novelty 30, pacing 25. Scores are integers. The same lines pick the same reply on every CPU.

Tie break, in order: higher total, higher continuity, higher novelty, shorter word count, lexicographic text, original index.

## API

```rust
use horbm_dialogue::{select_reply, DialogueState};

let mut state = DialogueState::new();
let candidates = [
    "The kettle is on the hob. Shall I pour a cup?",
    "ok",
];
let reply = select_reply("where is the kettle", &candidates, &mut state);
```

`select_reply(input, candidates, &mut state)` ranks against history as it stood before the call, then stores the user line and the chosen bot line. The ring keeps at most 8 turns.

Also exported:

- `rank_candidates` — every non-empty candidate, best first
- `score_candidate` — continuity, novelty, pacing, total
- `DialogueState::clear` — drop the session ring

## Build

Standalone crate. Own `Cargo.toml`. Not a member of the repo root workspace.

On the laptop, from the repo root:

```bash
cargo test --manifest-path horbm-core/horbm-dialogue/Cargo.toml
```

Tests use tiny synthetic sentences written for this crate. They do not load a dialogue corpus.

## Design notes

XiaoIce ranks retrieved replies for engagement and topic match. Cleverbot stitches a next turn from similar prior talk. This crate keeps that shape and drops the learned ranker: overlap, anti-repeat, and pacing only.

No third-party crate is linked. Rust standard library only.

## Licence

MIT. © 2026 Galion Labs.
