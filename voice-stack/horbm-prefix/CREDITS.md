# Credits

`horbm-prefix` itself is MIT. It compiles no model weights and no dialogue text.

| Piece | Version | Code license | Weights | Grant |
|---|---|---|---|---|
| fst | 0.4.7 | MIT OR Unlicense, Andrew Gallant (BurntSushi), <https://github.com/BurntSushi/fst> | none | permissive |
| flate2 | 1.0 | MIT OR Apache-2.0 | none | permissive |
| tar | 0.4 | MIT OR Apache-2.0 | none | permissive |
| zip | 0.6 | MIT | none | permissive |
| serde / serde_json | 1.0 | MIT OR Apache-2.0 | none | permissive |

The built `prefix.fst`, `replies.fst`, `replies.pack`, and the English dialogue they are trained on are research-only (mixed licences, including CC BY-NC and CC BY-NC-SA). They are not dependencies of this crate. Load a local prefix index with `GALION_PREFIX_INDEX`. The 7881 duplex server does not load `replies.fst` or `replies.pack`, and it does not speak them. Text-only chat on port 7884 may load those local files for everyday conversation. Do not commit them.

`replies.fst` uses the same `fst` map (code MIT OR Unlicense, permissive; no weights). `replies.pack` is the reply text. The dialogue licences are restrictive for a public release (CC BY-NC and CC BY-NC-SA on DailyDialog, EmpatheticDialogues, and OpenSubtitles). Blended Skill Talk and PersonaChat/ConvAI2 are CC BY 4.0 (permissive). The pack as built mixes those, so the built files stay research-only.

A spoken turn is a Galion phrasebook line, else a knowledge card whose title or alias contains a content word, else exactly `I don't know.` The phrasebook is original MIT text in `voice-stack/local-server` (`phrasebook.txt`, no weights). See `voice-stack/local-server/CREDITS.md`. The reply pack is not spoken.
