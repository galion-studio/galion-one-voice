// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs

//! Size limits for `galion-companion/1`. PROTOCOL.md is the same table.

/// Schema string on every frame.
pub const SCHEMA: &str = "galion-companion/1";

/// Whole JSON text frame, in bytes.
pub const MAX_FRAME_BYTES: usize = 32_768;

/// `text` on `text_turn` and `reply`.
pub const MAX_TEXT_BYTES: usize = 8_192;

/// `session_id`.
pub const MAX_SESSION_ID_CHARS: usize = 64;

/// `action_id`.
pub const MAX_ACTION_ID_CHARS: usize = 64;

/// `card_id`.
pub const MAX_CARD_ID_CHARS: usize = 64;

/// `summary` on `action_prompt`.
pub const MAX_SUMMARY_BYTES: usize = 512;

/// `provenance` on `reply`.
pub const MAX_PROVENANCE_BYTES: usize = 256;

/// `error.message`.
pub const MAX_MESSAGE_BYTES: usize = 256;

/// `error.code`.
pub const MAX_CODE_CHARS: usize = 40;

/// Viewport width or height, CSS pixels.
pub const MAX_VIEWPORT: u32 = 16_384;

/// Upper bound on `latency_ms`.
pub const LATENCY_MS_MAX: u32 = 600_000;

/// JSON keys that must never appear on a frame.
pub const FORBIDDEN_KEYS: &[&str] = &[
    "token",
    "password",
    "secret",
    "credential",
    "credentials",
    "api_key",
    "authorization",
    "session_token",
    "pairing_token",
    "private_key",
];
