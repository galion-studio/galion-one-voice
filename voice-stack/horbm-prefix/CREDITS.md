# Credits

`horbm-prefix` itself is MIT. It compiles no model weights and no dialogue text.

| Piece | Version | Code license | Weights | Grant |
|---|---|---|---|---|
| fst | 0.4.7 | MIT OR Unlicense, Andrew Gallant (BurntSushi), <https://github.com/BurntSushi/fst> | none | permissive |
| flate2 | 1.0 | MIT OR Apache-2.0 | none | permissive |
| tar | 0.4 | MIT OR Apache-2.0 | none | permissive |
| zip | 0.6 | MIT | none | permissive |
| serde / serde_json | 1.0 | MIT OR Apache-2.0 | none | permissive |

The built `prefix.fst` and the English dialogue it is trained on are research-only (mixed licences, including CC BY-NC and CC BY-NC-SA). They are not dependencies of this crate. Load a local index with `GALION_PREFIX_INDEX`. Do not commit it.

The spoken reply does not come from this index. A duplex turn speaks a HORBM knowledge card, or exactly `I don't know.`
