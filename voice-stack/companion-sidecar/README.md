# Companion sidecar

Opt-in grounded companion trial for Galion One. Separate process. Loopback only. Live `7881` is untouched.

This folder is the whole trial: a tiny HTTP sidecar, a weight fetch script, and a laptop abstention bench. Nothing here is wired into `samantha-local`.

Laptop gate not run yet — written on cloud VM (no tests/benchmarks/servers run here). Ready for laptop trial on GALION-STUDIO (`G:\galion`).

## What it does

`server.py` is Python 3 standard library only. It binds `127.0.0.1:7883` only after `--listen`. `--port` overrides the port. Ports `7881` and `7882` are refused.

- `GET /health` → `{ "backend", "model", "ready" }`
- `POST /v1/respond` with `{ "user_text", "phrasebook_hit", "matched_cards" }`

Honesty contract:

1. If `phrasebook_hit` is present, that line is returned immediately. No model call. `first_token_ms` is `0`.
2. If `matched_cards` is empty and the line is not simple small talk, the reply is exactly `I don't know.`
3. Otherwise the sidecar calls a local loopback model: `llama-server` on `127.0.0.1:11435`, or `ollama` on `127.0.0.1:11434`, running `Qwen3-0.6B`. The system prompt is warm, concise Samantha V2 tone. Facts must come from `matched_cards`. Unsupported questions get `I don't know.`

The JSON reply is `{ "reply", "grounded", "first_token_ms", "total_ms", "backend" }`.

## Laptop trial (WSL Ubuntu)

From `G:\galion` in WSL:

```bash
cd /mnt/g/galion/voice-stack/companion-sidecar
chmod +x fetch-qwen3-0.6b.sh laptop-bench.sh
./fetch-qwen3-0.6b.sh
```

`fetch-qwen3-0.6b.sh` downloads the Apache-2.0 Qwen3-0.6B Q4_K_M weight file into gitignored `data/` and checks sha256 `b0638f08417a2d3c8652760462eb5407c6e30173cf9608ad0820757a281eea0e`. It then looks for `llama-server` or `ollama` and prints start instructions. It does not use root and it does not start a listener.

If `llama-server` is present, start it on loopback `11435` with the printed command, CPU only (`-ngl 0`). If only Ollama is present:

```bash
ollama pull qwen3:0.6b
```

Then run the 10-turn bench:

```bash
cd /mnt/g/galion/voice-stack/companion-sidecar
./laptop-bench.sh
```

The bench runs only under WSL. It covers greeting, "how are you", "what's your name", three grounded card questions, and four unsupported or trick questions that must abstain with exactly `I don't know.` It records real `first_token_ms` and `total_ms` from this laptop. Unrun numbers stay unmeasured.

Start the sidecar by hand only when you want it:

```bash
python3 server.py --listen --port 7883
curl -sS http://127.0.0.1:7883/health
```

Without `--listen`, `server.py` exits and does not bind.

## Exit codes

`fetch-qwen3-0.6b.sh`

- `0` weights present and sha256 matches
- `1` download sha256 mismatch
- `2` missing `python3`, `curl`, or `sha256sum`

`laptop-bench.sh`

- `0` all four abstention checks passed
- `1` at least one abstention check failed
- `2` not WSL, missing weights or runtime, or sidecar did not start

`server.py`

- `0` stopped after `--listen`
- `2` did not listen (`--listen` omitted, bad port, or refused `7881`/`7882`)

## Credits

See [`CREDITS.md`](CREDITS.md). Qwen3-0.6B code and weights are Apache-2.0 (permissive). llama.cpp is MIT (permissive).
