# horbm-composer

Perpetual Open MIT License. © 2026 Galion Labs.

Deterministic clause composer for one matched HORBM knowledge card. A title, a summary, bullet facts, and a source domain go in. A short spoken reply comes out. Provenance stays beside that reply for a collapsed Show more panel.

This crate is standalone. It is not a member of the root workspace or of `horbm/Cargo.toml`. It does not load cards, open a knowledge directory, or call a model.

## What it speaks

| Mode | Spoken reply |
|---|---|
| `Concise` | Lead clause, at most two sentences. |
| `JarvisBrief` | Lead clause, one sentence, tighter length cap. |
| `FollowUpMore` | Next unsaid sentence or fact from the same card. The lead is not repeated. |

The lead clause is the cleaned summary. If the summary is empty or unspeakable, the first fact is the lead. If both are empty, the title is the lead. If every field is empty after cleaning, the spoken line is exactly `I don't know.`

Follow-up walks remaining summary sentences, then unused facts. Past the last unit the spoken line is the same honest `I don't know.` The composer does not invent a filler sentence.

Spoken prose drops markdown markers, URLs, and citation brackets. Those URLs and citations, plus the cleaned title and the source domain, return on `Provenance`.

Raw JSON and a long catalog wall are not spoken. A JSON-looking field is skipped. A long summary is cut at two sentences and at `SPOKEN_CHAR_CAP` characters.

## Use

```rust
use horbm_composer::{compose, compose_from, MatchedCard, Mode};

let card = MatchedCard::new(
    "Kettle",
    "The kettle is on the hob.",
    ["The hob is in the kitchen."],
    "fixture.local",
);

let first = compose(&card, Mode::Concise);
let more = compose_from(&card, Mode::FollowUpMore, first.spoken_clauses);
```

`first.spoken` is `The kettle is on the hob.` `more.spoken` is `The hob is in the kitchen.` `first.provenance` holds the title and domain for Show more.

## Laptop test

Tests are written here. They are meant to run on the laptop, from this directory:

```bash
cd horbm-core/horbm-composer
cargo test
```

The tests build tiny synthetic `MatchedCard` values in Rust. They do not read a knowledge pack and they do not commit card files.

## Licence

MIT. Standard library only. No third-party crate is linked.
