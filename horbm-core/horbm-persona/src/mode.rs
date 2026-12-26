// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Companion mode from the user turn.
//!
//! Samantha: conversational chat, questions, ordinary talk.
//! Jarvis: a direct OS command. Detection is a byte scan. No model.

/// The two Galion companion modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanionMode {
    /// Warm, curious, natural pacing.
    Samantha,
    /// Calm, ultra-precise command mode.
    Jarvis,
}

impl CompanionMode {
    /// Stable id.
    pub fn as_str(self) -> &'static str {
        match self {
            CompanionMode::Samantha => "samantha",
            CompanionMode::Jarvis => "jarvis",
        }
    }
}

/// Imperative verbs that start a direct OS command.
const COMMAND_VERBS: &[&[u8]] = &[
    b"open", b"close", b"start", b"stop", b"kill", b"run", b"launch", b"quit", b"exit", b"mute",
    b"unmute", b"play", b"pause", b"resume", b"set", b"get", b"list", b"show", b"hide", b"lock",
    b"unlock", b"sleep", b"shutdown", b"reboot", b"restart", b"copy", b"move", b"delete", b"remove",
    b"mkdir", b"touch", b"chmod", b"mount", b"unmount", b"install", b"uninstall", b"update",
    b"enable", b"disable", b"connect", b"disconnect", b"send", b"save", b"load", b"reload",
    b"refresh", b"clear", b"reset", b"volume", b"brightness",
];

/// Bare shell / tool tokens. A turn that starts with one of these is a command.
const SHELL_TOKENS: &[&[u8]] = &[
    b"ls", b"cd", b"pwd", b"cat", b"echo", b"grep", b"find", b"ps", b"top", b"df", b"du", b"git",
    b"cargo", b"npm", b"pip", b"ssh", b"scp", b"curl", b"wget", b"ping", b"make", b"rustc",
];

/// Question openers. A question stays conversational even if a command verb appears later.
const QUESTION_OPENERS: &[&[u8]] = &[
    b"who", b"what", b"when", b"where", b"why", b"how", b"is", b"are", b"am", b"do", b"does",
    b"did", b"can", b"could", b"would", b"will", b"shall", b"should", b"may", b"might", b"tell",
    b"explain", b"describe",
];

/// Detect Samantha vs Jarvis from the user turn.
///
/// Empty text is Samantha (conversational rest). A question mark or a question
/// opener keeps Samantha. After stripping a short polite prefix, a command verb,
/// a shell token, or a path-like token selects Jarvis.
pub fn detect_mode(user_text: &str) -> CompanionMode {
    let bytes = user_text.as_bytes();
    let trimmed = trim_ascii(bytes);
    if trimmed.is_empty() {
        return CompanionMode::Samantha;
    }
    if contains_question_mark(trimmed) {
        return CompanionMode::Samantha;
    }
    let mut rest = strip_polite_prefix(trimmed);
    rest = trim_ascii(rest);
    if rest.is_empty() {
        return CompanionMode::Samantha;
    }
    if starts_with_any_word(rest, QUESTION_OPENERS) {
        return CompanionMode::Samantha;
    }
    if starts_with_any_word(rest, COMMAND_VERBS) || starts_with_any_word(rest, SHELL_TOKENS) {
        return CompanionMode::Jarvis;
    }
    if has_path_token(rest) {
        return CompanionMode::Jarvis;
    }
    CompanionMode::Samantha
}

fn trim_ascii(bytes: &[u8]) -> &[u8] {
    let mut start = 0;
    let mut end = bytes.len();
    while start < end && bytes[start].is_ascii_whitespace() {
        start += 1;
    }
    while end > start && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    &bytes[start..end]
}

fn contains_question_mark(bytes: &[u8]) -> bool {
    bytes.iter().any(|&b| b == b'?')
}

fn strip_polite_prefix(bytes: &[u8]) -> &[u8] {
    const PREFIXES: &[&[u8]] = &[
        b"please ",
        b"hey galion ",
        b"ok galion ",
        b"okay galion ",
        b"galion ",
        b"hey jarvis ",
        b"jarvis ",
        b"hey samantha ",
        b"samantha ",
    ];
    let mut rest = bytes;
    loop {
        let lower_starts = |p: &[u8]| starts_with_ignore_ascii_case(rest, p);
        if let Some(p) = PREFIXES.iter().copied().find(|p| lower_starts(p)) {
            rest = trim_ascii(&rest[p.len()..]);
            continue;
        }
        return rest;
    }
}

fn starts_with_ignore_ascii_case(hay: &[u8], prefix: &[u8]) -> bool {
    hay.len() >= prefix.len() && hay[..prefix.len()].eq_ignore_ascii_case(prefix)
}

fn first_word(bytes: &[u8]) -> &[u8] {
    let mut n = 0;
    while n < bytes.len() && (bytes[n].is_ascii_alphanumeric() || bytes[n] == b'-' || bytes[n] == b'_') {
        n += 1;
    }
    &bytes[..n]
}

fn starts_with_any_word(bytes: &[u8], words: &[&[u8]]) -> bool {
    let w = first_word(bytes);
    if w.is_empty() {
        return false;
    }
    words.iter().any(|cand| w.eq_ignore_ascii_case(cand))
}

fn has_path_token(bytes: &[u8]) -> bool {
    // Unix path, Windows drive, or a relative `./` / `../`.
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'/' || b == b'\\' {
            return true;
        }
        if i + 1 < bytes.len() && bytes[i].is_ascii_alphabetic() && bytes[i + 1] == b':' {
            return true;
        }
        i += 1;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversational_chat_is_samantha() {
        assert_eq!(detect_mode("How was your day?"), CompanionMode::Samantha);
        assert_eq!(detect_mode("Tell me about the stars"), CompanionMode::Samantha);
        assert_eq!(detect_mode("I had a long afternoon"), CompanionMode::Samantha);
        assert_eq!(detect_mode(""), CompanionMode::Samantha);
        assert_eq!(detect_mode("   "), CompanionMode::Samantha);
    }

    #[test]
    fn direct_os_commands_are_jarvis() {
        assert_eq!(detect_mode("open the browser"), CompanionMode::Jarvis);
        assert_eq!(detect_mode("Please mute"), CompanionMode::Jarvis);
        assert_eq!(detect_mode("ls /tmp"), CompanionMode::Jarvis);
        assert_eq!(detect_mode("set volume to 20"), CompanionMode::Jarvis);
        assert_eq!(detect_mode("stop"), CompanionMode::Jarvis);
        assert_eq!(detect_mode("cargo test"), CompanionMode::Jarvis);
        assert_eq!(detect_mode(r"open G:\galion"), CompanionMode::Jarvis);
        assert_eq!(detect_mode("Hey Galion, close the window"), CompanionMode::Jarvis);
    }

    #[test]
    fn questions_about_commands_stay_samantha() {
        assert_eq!(detect_mode("How do I open the browser?"), CompanionMode::Samantha);
        assert_eq!(detect_mode("Can you open the browser?"), CompanionMode::Samantha);
        assert_eq!(detect_mode("What does mute do"), CompanionMode::Samantha);
    }

    #[test]
    fn mode_ids_are_stable() {
        assert_eq!(CompanionMode::Samantha.as_str(), "samantha");
        assert_eq!(CompanionMode::Jarvis.as_str(), "jarvis");
    }
}
