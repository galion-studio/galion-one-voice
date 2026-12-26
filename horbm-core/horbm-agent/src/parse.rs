// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Phrase parser. Fixed English cues, no model.
//!
//! The scan is case-insensitive. A negated command (`don't set a timer`,
//! `do not forget`) is conversation. HORBM recall cues (`do you remember`,
//! `what did I tell you`) stay conversation.

use crate::{Route, ToolArgs, ToolCall, ToolKind};

/// Parse one utterance. Unknown, empty, or incomplete lines are conversation.
pub fn parse(heard: &str) -> Route {
    let line = normalize(heard);
    if line.is_empty() {
        return Route::Conversation;
    }
    if is_negated_command(&line) {
        return Route::Conversation;
    }
    if let Some(call) = parse_timer(&line) {
        return Route::Action(call);
    }
    if let Some(call) = parse_health(&line) {
        return Route::Action(call);
    }
    if let Some(call) = parse_find(&line) {
        return Route::Action(call);
    }
    if let Some(call) = parse_open(&line) {
        return Route::Action(call);
    }
    if let Some(call) = parse_forget(&line) {
        return Route::Action(call);
    }
    if let Some(call) = parse_remember(&line) {
        return Route::Action(call);
    }
    if let Some(call) = parse_mode(&line) {
        return Route::Action(call);
    }
    Route::Conversation
}

fn parse_timer(line: &str) -> Option<ToolCall> {
    const CUES: &[&str] = &[
        "set a timer for ",
        "set a timer ",
        "set timer for ",
        "set timer ",
        "start a timer for ",
        "start a timer ",
        "timer for ",
        "timer ",
    ];
    let rest = strip_cue(line, CUES)?;
    let seconds = parse_duration(rest)?;
    if seconds == 0 {
        return None;
    }
    Some(ToolCall::new(ToolKind::SetTimer, ToolArgs::seconds(seconds)))
}

fn parse_health(line: &str) -> Option<ToolCall> {
    const EXACT: &[&str] = &[
        "check system health",
        "check the system health",
        "system health",
        "health check",
        "system status",
        "check system status",
        "how's the system",
        "hows the system",
        "how is the system",
        "is the system ok",
        "is the system okay",
        "how's the laptop",
        "hows the laptop",
        "how is the laptop",
    ];
    if EXACT.iter().any(|cue| line == *cue) {
        Some(ToolCall::new(
            ToolKind::CheckSystemHealth,
            ToolArgs::none(),
        ))
    } else {
        None
    }
}

fn parse_find(line: &str) -> Option<ToolCall> {
    const CUES: &[&str] = &[
        "find the local file ",
        "find local file ",
        "find the file ",
        "find file ",
        "locate the file ",
        "locate file ",
        "where is the file ",
        "where is file ",
        "search for the file ",
        "search for file ",
    ];
    let rest = strip_cue(line, CUES)?;
    let query = rest.trim();
    if query.is_empty() {
        return None;
    }
    Some(ToolCall::new(
        ToolKind::FindLocalFile,
        ToolArgs::text(query),
    ))
}

fn parse_open(line: &str) -> Option<ToolCall> {
    const CUES: &[&str] = &[
        "open the local url ",
        "open local url ",
        "open the url ",
        "open url ",
        "open the page ",
        "open page ",
        "open ",
    ];
    let rest = strip_cue(line, CUES)?;
    let target = rest.trim();
    if !is_local_target(target) {
        return None;
    }
    Some(ToolCall::new(
        ToolKind::OpenLocalUrl,
        ToolArgs::text(target),
    ))
}

fn parse_forget(line: &str) -> Option<ToolCall> {
    const CUES: &[&str] = &[
        "please forget that ",
        "please forget ",
        "forget that ",
        "forget about ",
        "forget ",
    ];
    let rest = strip_cue(line, CUES)?;
    let fact = rest.trim();
    if fact.is_empty() || fact == "that" || fact == "it" {
        return None;
    }
    Some(ToolCall::new(ToolKind::ForgetFact, ToolArgs::text(fact)))
}

fn parse_remember(line: &str) -> Option<ToolCall> {
    if line.starts_with("do you remember")
        || line.starts_with("what did i tell you")
        || line.starts_with("what do you remember")
    {
        return None;
    }
    const CUES: &[&str] = &[
        "please remember that ",
        "please remember ",
        "remember that ",
        "remember ",
    ];
    let rest = strip_cue(line, CUES)?;
    let fact = rest.trim();
    if fact.is_empty() {
        return None;
    }
    Some(ToolCall::new(ToolKind::RememberFact, ToolArgs::text(fact)))
}

fn parse_mode(line: &str) -> Option<ToolCall> {
    const CUES: &[&str] = &[
        "switch mode to ",
        "switch the mode to ",
        "change mode to ",
        "change the mode to ",
        "set mode to ",
        "set the mode to ",
        "switch to ",
    ];
    let rest = strip_cue(line, CUES)?;
    let mode = rest
        .strip_suffix(" mode")
        .unwrap_or(rest)
        .trim();
    if mode.is_empty() {
        return None;
    }
    Some(ToolCall::new(ToolKind::SwitchMode, ToolArgs::text(mode)))
}

fn parse_duration(rest: &str) -> Option<u64> {
    let rest = rest.trim();
    let (number, unit) = split_number_unit(rest)?;
    let n: u64 = number.parse().ok()?;
    let mul = match unit {
        "s" | "sec" | "secs" | "second" | "seconds" => 1,
        "m" | "min" | "mins" | "minute" | "minutes" => 60,
        "h" | "hr" | "hrs" | "hour" | "hours" => 3600,
        _ => return None,
    };
    n.checked_mul(mul)
}

fn split_number_unit(rest: &str) -> Option<(&str, &str)> {
    let bytes = rest.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == 0 {
        return None;
    }
    let number = &rest[..i];
    let unit = rest[i..].trim();
    if unit.is_empty() {
        // Bare number: minutes, the usual spoken timer.
        Some((number, "minutes"))
    } else {
        Some((number, unit))
    }
}

fn is_local_target(target: &str) -> bool {
    if target.is_empty() {
        return false;
    }
    let lower = target.to_ascii_lowercase();
    if lower.starts_with("file://") {
        return true;
    }
    if is_loopback_http(&lower) {
        return true;
    }
    if is_windows_path(target) {
        return true;
    }
    target.starts_with('/') && !target.starts_with("//")
}

fn is_loopback_http(lower: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "http://127.0.0.1",
        "https://127.0.0.1",
        "http://localhost",
        "https://localhost",
        "http://[::1]",
        "https://[::1]",
    ];
    PREFIXES.iter().any(|p| {
        lower == *p
            || lower.starts_with(&format!("{p}/"))
            || lower.starts_with(&format!("{p}:"))
    })
}

fn is_windows_path(target: &str) -> bool {
    let b = target.as_bytes();
    b.len() >= 3
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && (b[2] == b'\\' || b[2] == b'/')
}

fn is_negated_command(line: &str) -> bool {
    const NEG: &[&str] = &[
        "don't ",
        "dont ",
        "do not ",
        "never ",
        "please don't ",
        "please dont ",
        "please do not ",
    ];
    NEG.iter().any(|n| line.starts_with(n))
}

fn strip_cue<'a>(line: &'a str, cues: &[&str]) -> Option<&'a str> {
    for cue in cues {
        if let Some(rest) = line.strip_prefix(cue) {
            return Some(rest);
        }
        let bare = cue.trim_end();
        if line == bare {
            return Some("");
        }
    }
    None
}

fn normalize(heard: &str) -> String {
    let mut out = String::new();
    let mut prev_space = true;
    for c in heard.chars() {
        if c.is_ascii_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
            continue;
        }
        if c.is_ascii_alphanumeric()
            || matches!(
                c,
                ':' | '/' | '\\' | '.' | '_' | '-' | '[' | ']' | '\'' | '?' | '=' | '&'
            )
        {
            // Apostrophe stays so "how's" and "don't" survive.
            out.push(c.to_ascii_lowercase());
            prev_space = false;
        } else if !prev_space {
            out.push(' ');
            prev_space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    while out.ends_with('?') {
        out.pop();
    }
    out.strip_prefix("please ")
        .unwrap_or(out.as_str())
        .trim()
        .to_string()
}
