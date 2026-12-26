# horbm-truth

Perpetual Open MIT License. © 2026 Galion Labs.

Deterministic truth and provenance gate for HORBM. One call decides whether a ranked factual hit may be spoken. A miss is exactly `I don't know.`

This crate is standalone. It has its own `Cargo.toml` and workspace. It is not a member of the repo root workspace, of `horbm/`, or of `voice-stack/`. It has no dependencies.

## What the gate does

`TruthGate::evaluate(candidates)` runs on the CPU. It does not load a model, open a socket, or read a card file. The caller already ranked the hits.

A speak requires all of the following on the top-1 candidate:

1. At least one source. Zero sources is a miss.
2. Status is not `unsourced - needs review`.
3. No source URL on `wikipedia.org` or `wikidata.org` (including language hosts such as `en.wikipedia.org`). Wikipedia is not an accepted source.
4. In production mode, no source labelled `fixture:*`. A fixture never passes as a real factual answer.
5. Top-1 score at least [`MIN_SCORE`].
6. Top-1 beats top-2 by at least [`MIN_MARGIN`] (HORBM ranker decision #41: speak only when the best card clearly beats the next). A tie or a close lead is a miss. One candidate and no runner-up skips the margin check.

Higher score wins. The comparison is two `f32` values already in hand.

```rust
use horbm_truth::{Candidate, GateDecision, TruthGate};

let sources = ["https://doi.org/10.1000/example"];
let hit = Candidate::fact("kettle", 0.92, &sources);
let decision = TruthGate::evaluate(&[hit]);
match decision {
    GateDecision::Speak { record_id, sources, confidence, margin } => {
        let _ = (record_id, sources, confidence, margin);
    }
    GateDecision::DontKnow { reason } => {
        assert_eq!(decision.spoken(), "I don't know.");
        let _ = reason;
    }
}
```

`GateDecision::DontKnow { reason }` always speaks `I don't know.` `reason` is the gate's short cause (`no candidates`, `unsourced`, `unsourced - needs review`, `wikipedia`, `wikidata`, `fixture`, `below minimum score`, `close tie`). It is not spoken.

## Modes

| Constructor | Fixture sources |
| --- | --- |
| `TruthGate::evaluate` / `TruthGate::production` | `fixture:*` is a miss |
| `TruthGate::allow_fixtures` | fixture sources may pass the other rules |

Production is the default. Tests that need a fixture hit use `allow_fixtures`. A live turn uses production.

## Laptop test

Do not treat an unrun gate as a pass. On the laptop (`G:\galion`):

```bash
cargo test --manifest-path horbm-core/horbm-truth/Cargo.toml
```

The unit tests cover a sourced hit, unsourced rejection, Wikipedia rejection, `fixture:` rejection, close-tie rejection, and the spoken miss `I don't know.` A timing sample in the tests checks that one `evaluate` stays under 5 ms. That sample is a local check, not a published laptop number until it has been run there.

## Licence

MIT. Copyright (c) 2026 Galion Labs. No third-party crates.
