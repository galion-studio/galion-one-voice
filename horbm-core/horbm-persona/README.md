# horbm-persona

Live emotion and persona signal bridge for HORBM.

Perpetual Open MIT License. © 2026 Galion Labs.

This crate turns a live reading into **structural** reply parameters. It does not speak, does not write a comfort line, and does not invent a feeling. Empathy here is the same live weight `galion-emotion` already computes from an 80 ms caller frame: pacing, brevity, directness, and an OKLCH accent.

Samantha is the conversational register: warm, curious, natural pacing. Jarvis is the command register: calm, ultra-precise, short. A direct OS command switches to Jarvis. Conversational chat stays on Samantha.

The clock is the locked heartbeat: **80 ms**, 12.5 Hz (`LOCKS.toml` `[clock]`).

## What it does

1. **Mode.** `detect_mode` reads the user turn. Imperatives, shell tokens, and path-like tokens select Jarvis. Questions and ordinary chat select Samantha.
2. **Signal.** `LiveSignal::Emotion` is one 80 ms vector `{ valence, arousal, dominance }` plus confidence. `LiveSignal::Text` is text-turn pacing only (duration, character count, gap). Text does not invent a VAD score.
3. **Output.** `ResponseParams`: `max_sentences`, `pause_ms`, `directness`, `ui_accent_oklch`. Numbers only.

No caller frame, confidence under 0.2, or a missing signal leaves empathy weight `e` at 0. That is the same deny-as-no-frame rule as `galion-emotion`.

## Empathy weight

Copied from `galion-emotion` `empathy_weight` / `docs/galion-voice-v2/EMPATHY.md`, not reinvented:

`e` is 0 unless the coarse label is Sad, Tired, Anxious, or Angry. Then:

```text
e = confidence · clamp(−valence / 0.6, 0, 1)
```

Joy, calm, and a low-confidence frame stay at 0. Anger is answered (pause up, sentences down, accent toward heather). It is not copied, and it is not a sentence.

## Rest columns

Design knobs from `docs/galion-voice-v2/personas/voice/{samantha,jarvis}.toml` and `horbm/crates/horbm-persona/personas/samantha.toml`:

| Mode | Rest sentences | Rest pause | Pause at e = 1 | Rest directness |
|---|---|---|---|---|
| Samantha | 2 | 0 ms | 250 ms | 0.42 |
| Jarvis | 1 | 80 ms | 120 ms | 0.92 |

High `e` on Samantha drops the sentence budget to 1. Jarvis stays at 1.

## OKLCH accent

Same anchors as `galion-emotion`:

- `e = 0`: `oklch(0.971 0.003 286)` — the locked mark `#F5F5F7`
- `e = 1`: `oklch(0.72 0.09 310)` — heather `#B695CF`
- in between: OKLab lerp

The locked circle fill stays `#F5F5F7`. This accent is a wash / UI decision, not a recolour of the one dot. Hue is never taken from a spectrum.

## Text-only pacing

When no emotion vector is present, cadence and gap adjust pause and directness only. A slow turn or a long gap lengthens the pause. A brisk turn raises directness a little. `e` stays 0. No lexical emotion is inferred.

## Build (laptop)

Do not treat a cloud run as a test result. On the laptop (`G:\galion`):

```bash
cargo test --manifest-path horbm-core/horbm-persona/Cargo.toml
```

Zero dependencies. CPU only. No LLM. No paid API.

## Credits

- Galion `galion-emotion` (`EmotionFrame`, `empathy_weight`, `NEUTRAL_OKLCH`, `EMPATHY_OKLCH`, OKLab lerp) — this crate restates those rules so it can stay standalone.
- Björn Ottosson, OKLab / OKLCH (public colour space used by that lerp).
- Persona rest columns: Galion Voice V2 drafts for Samantha and Jarvis.

Existing boot-time character files live in `horbm/crates/horbm-persona`. This crate is the live-signal bridge. It does not load those TOML files.

## Licence

MIT. See [LICENSE](LICENSE).

---

G.A.L.I.O.N. — General Autonomous Local Intelligence Open Network.
