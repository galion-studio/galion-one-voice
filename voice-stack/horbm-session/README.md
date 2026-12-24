# horbm-session

Standalone, CPU-only, in-memory session layer for HORBM. It classifies one
typed turn and keeps the last ten turns so a follow-up can reuse the active
topic. No model, no network, no disk, no extra crates.

Laptop gate:

```
cargo test -p horbm-session --manifest-path voice-stack/Cargo.toml
```

## Routing

`classify_turn(text, &session)` returns one of:

| Intent | Examples | Next step |
|---|---|---|
| `Greeting` | hi, hello, hey | small-talk reply |
| `Identity` | who are you, what is your name | identity reply |
| `SmallTalk` | how are you, what's up, thanks, bye | everyday chat |
| `FactualQuery` | what is water, why is the sky blue | HORBM knowledge cards |
| `FollowUp` | why?, tell me more, and what about X? | rewrite against the last 1–3 turns, then cards |

A knowledge miss stays `"I don't know."` (`MISS_REPLY`). This crate does not
read dialogue datasets and does not invent a fact.

## Stopword collision

HORBM card lookup drops stopwords, and both `who` and `how` are stopwords.
After that drop, `"who are you"` and `"how are you"` keep the same leftover
token `you`. Phrase matching runs first, so those two lines stay `Identity`
and `SmallTalk`.

## Session

`SessionMemory` is a 10-turn ring. Each turn stores
`(user_text, bot_text, source, topic_keywords, card_id)`. Topic keywords are
content words minus stopwords. `active_topic` and `active_card_id` come from
the last one to three turns. `recent_bot_replies` is there so a caller can
skip a repeated line. `reset()` starts a fresh chat. Nothing is written to
disk.

Follow-up rewrite examples:

- after `"what is photosynthesis"`, `"tell me more"` → query `photosynthesis`
- after the same turn, `"why?"` → query `why photosynthesis`
- `"and what about chlorophyll?"` → query `chlorophyll`
