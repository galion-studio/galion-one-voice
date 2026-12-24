# horbm-convo

Standalone CPU dialogue retrieval for HORBM. One turn looks up a reply in
the local `replies.fst` + `replies.pack` table that `horbm-prefix`
`build-replies` already writes. Optional `prefix.fst` loads when it sits
in the same directory. No LLM, no network, no paid API.

The built pack is research-only and is not in git. See `RESEARCH-ONLY.md`.
On the laptop the usual directory is
`/mnt/g/galion/work/horbm-prefix/index` (`G:\galion\work\horbm-prefix\index`).

```
export GALION_CONVO_REPLIES=/mnt/g/galion/work/horbm-prefix/index
```

`ConvoEngine::load` accepts that directory, `replies.fst`, or `replies.pack`.

## Lookup

`ConvoEngine::reply(input, recent_bot_replies, active_topic_keywords)`
returns a `ConvoCandidate { text, score, stage, latency_us }` or `None`.

1. Exact normalised match. Lowercase, trimmed punctuation, and contraction
   pairs (`i'm` / `im` / `i m`, `don't` / `dont` / `don t`).
2. Leading filler stripped (`hey`, `well`, `um`, `so`, …), then the longest
   stored prefix of the remaining line (suffix words dropped one at a time).
3. Token-overlap / bigram Jaccard over candidate buckets when the prefix
   stages miss.

The last 6 bot lines are skipped. Ultra-short garbage, broken encoding, and
mismatched persona claims are rejected. The score is honest: an exact hit
sits high, an overlap hit stays lower so a router can fall back.

The map is an [FST](https://github.com/BurntSushi/fst) (`fst` crate,
Andrew Gallant, MIT/Unlicense).

Laptop gate (do not treat a cloud VM run as a result):

```
cargo test -p horbm-convo
```

from `voice-stack/`.
