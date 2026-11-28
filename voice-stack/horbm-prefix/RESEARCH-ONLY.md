# RESEARCH-ONLY notice

**RESEARCH ONLY - private laptop asset - pre-pre-alpha - remove before any public release - to be replaced by synthetic data.**

This crate's *code* is MIT. The English dialogue sources under
`G:\galion\research-data\dialogue` and every built index under
`G:\galion\work\horbm-prefix\index` include third-party text under mixed
licences, including CC BY-NC and CC BY-NC-SA. That directory holds
`prefix.fst`, `replies.fst`, `replies.pack`, and `replies.meta.json`.
Those files must not be committed to git and must not ship in a public
perpetual-open-MIT release.

Sources used (English only; LCCC and KdConv are excluded):

- DailyDialog — CC BY-NC-SA 4.0 — http://yanran.li/dailydialog
- EmpatheticDialogues — CC BY-NC 4.0 — Meta / ParlAI
- Blended Skill Talk — CC BY 4.0 — ParlAI
- PersonaChat and ConvAI2 (deduplicated) — CC BY 4.0 — ParlAI
- OpenSubtitles English capped slice — CC BY-NC (OPUS)

The index structure uses the `fst` crate by Andrew Gallant (BurntSushi),
licensed MIT / Unlicense.
