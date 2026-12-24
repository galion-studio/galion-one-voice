# Credits

`horbm-convo` itself is MIT. It compiles no model weights and no dialogue text.

| Piece | Version | Code license | Weights | Grant |
|---|---|---|---|---|
| fst | 0.4.7 | MIT OR Unlicense, Andrew Gallant (BurntSushi), <https://github.com/BurntSushi/fst> | none | permissive |

The on-disk map is the same `replies.fst` / `replies.pack` pair written by
`voice-stack/horbm-prefix` (`build-replies`). Optional `prefix.fst` is the
same next-word map that crate already builds. Those files, and the English
dialogue they were trained on, are research-only. They are not in git.
See `voice-stack/horbm-prefix/CREDITS.md` and `RESEARCH-ONLY.md`.
