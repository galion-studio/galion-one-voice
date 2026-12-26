<!--
// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
-->

# `galion-companion/1`

This is the cross-device companion wire protocol. One primary companion core speaks it. Any surface — desktop, phone, smart TV, or watch — connects with the same typed JSON frames.

It is a separate schema from `galion-samantha-ws/1` (the one-dot voice socket on `127.0.0.1:7881`). This document does not change that socket.

The reference implementation is crate `horbm-protocol` in this directory.

## Bind

Default bind is loopback: `127.0.0.1`. `[::1]` is the same machine. `0.0.0.0` and every public address are refused.

A phone, TV, or watch on the local LAN may connect only after an explicit pairing opt-in on the host. Pairing is out of band. Pairing tokens, passwords, API keys, and session credentials never appear in these frames.

This crate does not open sockets. The host process chooses the loopback port and the path. Suggested path: `/v1/companion`.

## Transport

Each WebSocket text message is one JSON object. UTF-8. No binary frames in version 1. No PCM on this schema.

Maximum frame size: **32768 bytes**. A larger message is rejected before parse.

Every object carries:

| Field | Value |
| --- | --- |
| `schema` | exactly `galion-companion/1` |
| `type` | the frame name, `snake_case` |

Unknown fields are rejected. A missing `schema`, a different schema string, or an unknown `type` is rejected.

The first client frame is `hello`. The server answers `ready`. After that the client may send `text_turn`, `action_confirm`, `reset_session`, or `ping`. The server may send `reply`, `action_prompt`, `status`, `error`, or `pong`.

## Surfaces

`surface` is one of:

| Wire | Device |
| --- | --- |
| `desktop` | Desktop |
| `phone` | Phone |
| `smart_tv` | SmartTv |
| `watch` | Watch |

`viewport` is CSS pixels: `width` and `height`, each an integer from 1 through 16384.

## Client frames

### `hello`

```json
{"schema":"galion-companion/1","type":"hello","surface":"desktop","viewport":{"width":1280,"height":720}}
```

### `text_turn`

```json
{"schema":"galion-companion/1","type":"text_turn","session_id":"s1","text":"where is the kettle"}
```

`session_id` is a local opaque id, 1 to 64 characters from `[A-Za-z0-9._-]`. It is not a credential. `text` is 1 to 8192 UTF-8 bytes and contains no NUL.

### `action_confirm`

```json
{"schema":"galion-companion/1","type":"action_confirm","action_id":"a1","approved":true}
```

`action_id` uses the same id rules as `session_id`. `approved` is a JSON boolean.

### `reset_session`

```json
{"schema":"galion-companion/1","type":"reset_session"}
```

### `ping`

```json
{"schema":"galion-companion/1","type":"ping"}
```

The server answers `pong`.

## Server frames

### `ready`

```json
{"schema":"galion-companion/1","type":"ready","capabilities":{"text":true,"actions":true,"status":true}}
```

`capabilities` is three booleans: `text`, `actions`, `status`. A false bit means that surface must not send or expect that class of frame.

### `reply`

```json
{"schema":"galion-companion/1","type":"reply","text":"I don't know.","surface_mode":"full","source":"miss","card_id":null,"provenance":null,"latency_ms":12}
```

| Field | Rule |
| --- | --- |
| `text` | 1 to 8192 UTF-8 bytes, no NUL. A miss is exactly `I don't know.` |
| `surface_mode` | `glance` (watch), `panel` (phone), or `full` (desktop, smart TV) |
| `source` | `card`, `local`, or `miss` |
| `card_id` | card id, or `null` |
| `provenance` | short source note, 1 to 256 bytes, or `null`. Never a secret. |
| `latency_ms` | integer milliseconds, 0 through 600000 |

### `action_prompt`

```json
{"schema":"galion-companion/1","type":"action_prompt","action_id":"a1","summary":"Open the local note","risk":"low"}
```

`summary` is 1 to 512 UTF-8 bytes. `risk` is `low`, `medium`, or `high`. The client answers with `action_confirm`.

### `status`

```json
{"schema":"galion-companion/1","type":"status","mode":"idle","accent_oklch":{"l":0.971,"c":0.003,"h":286.0}}
```

`mode` is `idle`, `listening`, `thinking`, or `speaking`.

`accent_oklch` is OKLCH: `l` in `0.0..=1.0`, `c` in `0.0..=0.5`, `h` in `0.0..360.0`, all finite. The resting mark is `l=0.971`, `c=0.003`, `h=286`. The empathy anchor is `l=0.72`, `c=0.09`, `h=310`. This colour is a wash decision for the surface. It is not paint on the locked one-dot circle.

### `error`

```json
{"schema":"galion-companion/1","type":"error","code":"bad_frame","message":"frame rejected"}
```

`code` is 1 to 40 characters from `[a-z0-9_]`. `message` is 1 to 256 UTF-8 bytes. The message names the fault. It does not carry a transcript, a token, or a credential.

### `pong`

```json
{"schema":"galion-companion/1","type":"pong"}
```

## Size limits

| Limit | Bytes or count |
| --- | --- |
| Whole frame | 32768 bytes |
| `text` | 8192 bytes |
| `session_id`, `action_id`, `card_id` | 64 characters |
| `summary` | 512 bytes |
| `provenance` | 256 bytes |
| `error.message` | 256 bytes |
| `error.code` | 40 characters |

## Secrets

These names are forbidden as JSON keys on any object in a frame: `token`, `password`, `secret`, `credential`, `credentials`, `api_key`, `authorization`, `session_token`, `pairing_token`, `private_key`. A frame that carries one of those keys is rejected.

`session_id` and `action_id` are local opaque ids. They are not pairing material.

## Versioning

Version 1 is the string `galion-companion/1`. A later incompatible change uses `galion-companion/2`. A receiver that sees any other schema string rejects the frame. Additive optional fields are not used in version 1: unknown fields fail closed.

## Crate helpers

`encode_client` / `decode_client` and `encode_server` / `decode_server` round-trip the typed frames and apply the size and field checks above. `encode_*_bytes` / `decode_*_bytes` are the same helpers on UTF-8 bytes.
