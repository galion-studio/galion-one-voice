# What to try on the laptop

This is the live check. The cloud VM does not run it. Numbers below are the
bar, not a result. If a stamp is missing, it was not measured.

## Which page

After a test deploy, open `http://127.0.0.1:7882/` in the Windows browser.

That process is not the live one. The live one is `http://127.0.0.1:7881/`.
Leave 7881 alone unless you meant to swap it with `deploy.sh --live`.

Allow the microphone. Tap the dot once. After that, talk. You do not hold
a button. She should answer when you stop, and stop when you talk over her.

The page log is the list under the dot. One line per turn:

`heard | source | card | reply | worker first audio | frame gap | heard gap | heard first audio | heard stop`

A missing time says `not measured`.

## What to say

1. `hello` — a short greeting. The reply is not empty.
2. `how are you` — `I'm here.`
3. `what's your name` — `I'm Galion.`
4. `thanks` — `I'm here.`
5. `what is a kettle` — exactly `I don't know.`
6. Say a sentence, and while she is still speaking, start talking. The audio stops. `heard stop` is the time. The bar is 160 ms or less.

A miss is exactly `I don't know.` Nothing else is a miss.

## What good looks like

Read these off the log. Do not invent a number the log does not show.

| What you see | Good |
|---|---|
| heard first audio | under 200 ms |
| heard gap | under 300 ms on a normal turn |
| heard stop | 160 ms or less, and she actually went quiet |
| worker first audio | the server's own first-audio stamp. Missing means not measured |
| reply on a kettle question | `I don't know.` |

The duplex bar also asks for RTF under 1 (target under 0.3) and a p95 under
80 ms on each 80 ms chunk. This page does not print those. They are not
measured here.

She waits about 240 ms of quiet after a finished line, then speaks. After
`um`, `uh`, or a hanging word such as `and` or `the`, she waits about 640 ms.
`GALION_EOT_SILENCE_MS` moves only the finished-line wait, between 160 and
720, snapped to 80 ms. Nods stay off unless `GALION_BACKCHANNEL` is on.

`GET http://127.0.0.1:7882/health` should say `"ok": true` and `"duplex": true`.
`optional` includes `eot_silence` and `barge_ear`.

## Commands

From Ubuntu on WSL, repo at `/mnt/g/galion/work`. Nothing else is started.
The script binds `127.0.0.1:7882` only when you run it.

```sh
export RUSTUP_HOME=/opt/galion/rustup
export PATH="$RUSTUP_HOME/toolchains/1.100.1-x86_64-unknown-linux-gnu/bin:$PATH"
export GALION_HORBM_KNOWLEDGE=/mnt/g/galion/horbm/knowledge
cd /mnt/g/galion/work
bash scripts/laptop/deploy.sh
```

Exit 0 means `/health` was ok and the five typed lines passed. Then open
the page and do the mic check above. Exit 1 means the build, the start,
health, or a typed line failed. Exit 2 means the arguments were refused
(7881 without `--live`). Exit 3 means something else already holds the
port and was left alone. Exit 4 is only for `--live`, and it means the
automatic rollback failed.

To put the previous live start script back:

```sh
cd /mnt/g/galion/work
bash scripts/laptop/rollback.sh
```

Exit 0 means 7881 is healthy again, or there was no previous script and
7881 is stopped. Exit 1 means there was no backup, or health failed after
the restore. Exit 3 means 7881 was not samantha-local, so nothing changed.

`--live` swaps 7881. Do not use it for this page check.

```sh
bash scripts/laptop/deploy.sh --live
```
