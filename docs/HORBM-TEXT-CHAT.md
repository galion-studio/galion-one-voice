# HORBM text-only chat

Perpetual Open MIT License. (c) 2026 Galion Labs.

This is the local Cleverbot / XiaoIce style path: typed English in, a short stored reply out. It is not the Galion One voice page. Live voice stays on `127.0.0.1:7881`. Text chat uses `127.0.0.1:7884` and `GET /chat`. No LLM and no paid API sit on this path. A miss stays a miss. The process does not invent a fact.

The reply table is the existing `horbm-prefix` pack: `replies.fst` maps a normalised utterance to a group id, and `replies.pack` holds the top partner lines (`HREP` version 1). `prefix.fst` is the early-guess index. Those files, and the dialogue they came from, stay on the laptop. They are research-only and are not committed.

## Laptop paths

Galion on this machine lives on `G:\galion` only. Inside WSL `Galion-Ubuntu` those paths are under `/mnt/g/galion`.

| Role | Windows | WSL |
| --- | --- | --- |
| checkout | `G:\galion\work\galion-one-voice` or `G:\galion\src\galion-one-voice` | `/mnt/g/galion/work/galion-one-voice` or `/mnt/g/galion/src/galion-one-voice` |
| raw dialogue | `G:\galion\research-data\dialogue` | `/mnt/g/galion/research-data/dialogue` |
| built index | `G:\galion\work\horbm-prefix\index` | `/mnt/g/galion/work/horbm-prefix/index` |
| knowledge cards | `G:\galion\horbm\knowledge` | `/mnt/g/galion/horbm/knowledge` |

Env vars the chat process reads when the files are already on disk:

- `GALION_CONVO_REPLIES` — index directory, or `replies.fst` / `replies.pack`
- `GALION_PREFIX_INDEX` — `prefix.fst`
- `GALION_HORBM_KNOWLEDGE` — card directory
- `GALION_WSL_DISTRO` — default `Galion-Ubuntu`
- `GALION_WSL_CHECKOUT` — guest checkout if it is not one of the two paths above
- `GALION_HORBM_CHAT_CMD` — optional WSL command if the chat binary name differs

Unset reply or prefix paths stay off. The launcher does not download weights or dialogue.

## Clean the local dialogue pack

Python 3 standard library only. Point `--input` at the folder that already holds extracted JSONL, TSV, or TXT pairs. Chinese LCCC and KdConv files are skipped. The cleaner drops non-ASCII and mojibake, URLs, emails, phone numbers, empty or one-character lines, replies longer than 220 characters, and exact duplicate pairs. Stage directions such as `[laughs]` and `(sighs)` are stripped.

Dry run, no write:

```bat
py -3 G:\galion\work\galion-one-voice\tools\horbm-convo-pack\clean_dialogue_pack.py --input G:\galion\research-data\dialogue --dry-run --limit 5000
```

Write the cleaned pack outside git:

```bat
py -3 G:\galion\work\galion-one-voice\tools\horbm-convo-pack\clean_dialogue_pack.py --input G:\galion\research-data\dialogue --output G:\galion\work\horbm-convo-pack
```

The summary prints kept and dropped counts by reason. Output is `pairs.tsv`, `pairs.jsonl`, and `dialogues.jsonl` (`dataset`, `id`, `turns`). Do not commit those files.

Rebuild the reply table from the official raw archives with the existing builder, on the laptop:

```bash
cd /mnt/g/galion/work/galion-one-voice/voice-stack/horbm-prefix
cargo run --release --bin build-replies -- \
  /mnt/g/galion/research-data/dialogue \
  /mnt/g/galion/work/horbm-prefix/index
```

That writes `replies.fst`, `replies.pack`, and `replies.meta.json`. Do not commit them. The map uses the `fst` crate by Andrew Gallant (BurntSushi), MIT/Unlicense.

## One-click chat window

From Windows:

```bat
G:\galion\work\galion-one-voice\scripts\windows\start-horbm-chat.bat
```

The script checks `G:`, starts the text-chat server in WSL `Galion-Ubuntu` on `127.0.0.1:7884`, waits until `http://127.0.0.1:7884/chat` returns HTTP 200, prints that URL, and opens it in the default browser. Inside the guest it runs `scripts/run-horbm-chat.sh 7884` when that file is present, otherwise `samantha-local --text-only --port 7884`. Ctrl+C in that window stops the WSL server. Port 7881 is not started, stopped, or probed. The first start may compile `samantha-local`; the launcher waits up to ten minutes for `/chat`.

If `/chat` is already up, the launcher only opens the browser.

## Laptop verification

Run these on the laptop. Do not treat a cloud VM run as a result.

```bat
py -3 G:\galion\work\galion-one-voice\tools\horbm-convo-pack\clean_dialogue_pack.py --input G:\galion\research-data\dialogue --dry-run --limit 200
py -3 G:\galion\work\galion-one-voice\tools\horbm-convo-pack\clean_dialogue_pack.py --input G:\galion\research-data\dialogue --output G:\galion\work\horbm-convo-pack --limit 200
G:\galion\work\galion-one-voice\scripts\windows\start-horbm-chat.bat
```

Expect: a kept/dropped report, cleaned files under `G:\galion\work\horbm-convo-pack`, the printed URL `http://127.0.0.1:7884/chat`, and the live voice page on 7881 unchanged.
