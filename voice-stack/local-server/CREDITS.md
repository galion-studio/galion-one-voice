# Credits

Galion is open by default. This crate is MIT, free for everyone. Copyright (c) 2026 Galion Labs.

The Galion phrasebook (`phrasebook.txt`) is original text. It is not trained on a dialogue corpus and it is not built from DailyDialog, EmpatheticDialogues, Blended Skill Talk, PersonaChat, or OpenSubtitles.

| Piece | Version | Code license | Weights | Grant |
|---|---|---|---|---|
| phrasebook.txt | this crate | MIT, Galion Labs. Original lines from `docs/galion-voice-v2/personas/GALION-ONE.md` | none | permissive |
| `normalize` | `voice-stack/horbm-prefix` | MIT, this repository. No new crate | none | permissive |

No new third-party dependency was added for the phrasebook or the title gate. `horbm-prefix` already credits `fst` and the other crates it compiles. Those credits stay in `voice-stack/horbm-prefix/CREDITS.md`. The phrasebook does not use `fst` and it has no weights.

`prefix.fst` may still load. It is P(end of turn) only. On the 7881 duplex loop, `replies.fst` and `replies.pack` are not loaded and are not spoken. Text-only chat (`--text-only`, port 7884) may load those local files when `GALION_CONVO_REPLIES` points at them. The built pack mixes non-commercial dialogue. It stays a research file and is not committed. See `voice-stack/horbm-prefix/CREDITS.md`. The chat page uses no new crate.
