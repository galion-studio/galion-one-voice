// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Confirmation token for a [`NeedsConfirm`](crate::RiskLevel::NeedsConfirm) call.
//!
//! The token is FNV-1a of the kind and the arguments, eight hex digits.
//! The same call always yields the same token. A different fact or URL
//! yields a different token. No crate outside `std`.

use crate::{ToolCall, ToolKind};

/// Prompt returned instead of executing a `NeedsConfirm` call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfirmPrompt {
    pub token: String,
    pub call: ToolCall,
    pub message: String,
}

impl ConfirmPrompt {
    pub fn for_call(call: ToolCall) -> Self {
        let token = token_for(&call);
        let message = prompt_message(&call, &token);
        Self {
            token,
            call,
            message,
        }
    }
}

/// Eight hex digits for this exact call.
pub fn token_for(call: &ToolCall) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    hash = fnv(hash, call.kind.as_str().as_bytes());
    hash = fnv(hash, b"|");
    hash = fnv(hash, &call.args.seconds.to_le_bytes());
    hash = fnv(hash, b"|");
    hash = fnv(hash, call.args.text.as_bytes());
    format!("{:08x}", hash as u32)
}

fn fnv(mut hash: u64, bytes: &[u8]) -> u64 {
    for b in bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

fn prompt_message(call: &ToolCall, token: &str) -> String {
    let what = match call.kind {
        ToolKind::ForgetFact => format!("forget '{}'", call.args.text),
        ToolKind::OpenLocalUrl => format!("open '{}'", call.args.text),
        other => other.as_str().to_string(),
    };
    format!("Confirm {what}. Reply with confirm {token} to proceed, or cancel.")
}

/// What a follow-up line is, while a prompt is pending.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Reply {
    Cancel,
    Token(String),
    Other,
}

pub(crate) fn is_bare_affirmation(heard: &str) -> bool {
    matches!(
        normalize_reply(heard).as_str(),
        "yes" | "ok" | "okay" | "sure" | "confirm" | "y"
    )
}

pub(crate) fn read_reply(heard: &str) -> Reply {
    let line = normalize_reply(heard);
    if line.is_empty() {
        return Reply::Other;
    }
    if line == "cancel" || line == "no" || line == "stop" || line == "never mind" {
        return Reply::Cancel;
    }
    if let Some(token) = strip_prefix_token(&line, "confirm ") {
        return Reply::Token(token);
    }
    if let Some(token) = strip_prefix_token(&line, "yes ") {
        return Reply::Token(token);
    }
    if is_token(&line) {
        return Reply::Token(line);
    }
    Reply::Other
}

fn strip_prefix_token(line: &str, prefix: &str) -> Option<String> {
    let rest = line.strip_prefix(prefix)?.trim();
    if is_token(rest) {
        Some(rest.to_string())
    } else {
        None
    }
}

fn is_token(s: &str) -> bool {
    s.len() == 8 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

fn normalize_reply(heard: &str) -> String {
    let mut out = String::new();
    let mut prev_space = true;
    for c in heard.chars() {
        if c.is_ascii_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
            prev_space = false;
        } else if !prev_space {
            // Drop punctuation. "confirm: abcd1234" still yields the token.
            prev_space = false;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}
