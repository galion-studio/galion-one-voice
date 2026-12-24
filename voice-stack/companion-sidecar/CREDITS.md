# Credits

Galion is open by default. This sidecar is MIT, free for everyone. Copyright (c) 2026 Galion Labs.

The sidecar itself is original Python 3 standard-library code. It does not vendor a model runtime. Weights are fetched into gitignored `data/` and are not committed.

| Piece | Version | Code license | Weights license | Grant |
|---|---|---|---|---|
| Qwen3-0.6B | `Qwen/Qwen3-0.6B`, GGUF `Qwen/Qwen3-0.6B-GGUF` revision `1208e45d782fe18602c5eaf10e5758d5b0f24c03`, file `Qwen3-0.6B-Q4_K_M.gguf` | Apache-2.0, Alibaba Cloud / Qwen Team. Model card: <https://huggingface.co/Qwen/Qwen3-0.6B> | Apache-2.0, same card and the GGUF repo LICENSE | permissive |
| llama.cpp (`llama-server`) | user-installed, out of process, loopback `127.0.0.1:11435` | MIT, The ggml authors. <https://github.com/ggml-org/llama.cpp> | none (runtime only) | permissive |
| Ollama (optional fallback) | user-installed, out of process, loopback `127.0.0.1:11434` | MIT. <https://github.com/ollama/ollama> | none (runtime only; the pulled `qwen3:0.6b` weights stay Apache-2.0 from Qwen) | permissive |

Qwen3-0.6B code: Apache-2.0, permissive. Qwen3-0.6B weights: Apache-2.0, permissive. llama.cpp code: MIT, permissive.

No paid API is used. No weight file is stored in git.
