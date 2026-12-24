//! Reply quality: drop garbage, broken text, and persona claims that are
//! not this speaker.

use crate::normalize::{pack_normalize, words};

const PERSONA_MARKERS: &[&str] = &[
    "your persona",
    "partner's persona",
    "persona:",
    "as an ai",
    "as a language model",
    "language model",
    "i am chatgpt",
    "i'm chatgpt",
    "i am xiaoice",
    "i'm xiaoice",
    "i am cleverbot",
    "i'm cleverbot",
    "i am a chatbot named",
    "i'm a chatbot named",
    "my name is xiaoice",
    "my name is cleverbot",
    "my name is chatgpt",
];

const SHORT_OK: &[&str] = &[
    "ok",
    "okay",
    "yes",
    "no",
    "hi",
    "hey",
    "yo",
    "sure",
    "thanks",
    "thank you",
    "bye",
    "yep",
    "nope",
    "yeah",
    "nah",
];

/// True when `text` is a speakable conversational line.
pub fn accept_reply(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.contains('\u{FFFD}') {
        return false;
    }
    if trimmed.chars().any(|c| c.is_control() && c != '\n') {
        return false;
    }
    if !trimmed.chars().any(|c| c.is_alphanumeric()) {
        return false;
    }
    let low = trimmed.to_ascii_lowercase();
    if low.contains("http://") || low.contains("https://") || low.contains("www.") {
        return false;
    }
    if PERSONA_MARKERS.iter().any(|m| low.contains(m)) {
        return false;
    }
    let norm = pack_normalize(trimmed);
    if norm.is_empty() {
        return false;
    }
    let n = words(&norm).len();
    if n == 0 || n > 25 {
        return false;
    }
    if n == 1 && !SHORT_OK.contains(&norm.as_str()) && norm.len() < 3 {
        return false;
    }
    true
}

/// 1 or 2 sentences is the preferred shape. Extra sentences cost a little.
pub fn sentence_penalty(text: &str) -> f32 {
    let n = text
        .chars()
        .filter(|c| *c == '.' || *c == '!' || *c == '?')
        .count();
    if n <= 2 {
        0.0
    } else if n == 3 {
        0.08
    } else {
        0.16
    }
}

/// Last `window` bot lines, compared on the pack fold.
pub fn is_recent(text: &str, recent_bot_replies: &[&str], window: usize) -> bool {
    let want = pack_normalize(text);
    if want.is_empty() {
        return false;
    }
    let start = recent_bot_replies.len().saturating_sub(window);
    recent_bot_replies[start..]
        .iter()
        .any(|prev| pack_normalize(prev) == want)
}

pub fn topic_boost(reply: &str, key: &str, keywords: &[&str]) -> f32 {
    if keywords.is_empty() {
        return 0.0;
    }
    let hay = format!("{} {}", pack_normalize(reply), pack_normalize(key));
    let mut hits = 0u32;
    for raw in keywords {
        let k = pack_normalize(raw);
        if k.is_empty() {
            continue;
        }
        if hay.split(' ').any(|w| w == k) || hay.contains(&k) {
            hits += 1;
        }
    }
    (hits as f32 * 0.04).min(0.08)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_garbage_and_persona_claims() {
        assert!(!accept_reply("..."));
        assert!(!accept_reply("?"));
        assert!(!accept_reply(""));
        assert!(!accept_reply("see https://example.com now"));
        assert!(!accept_reply("your persona: i like tea"));
        assert!(!accept_reply("As an AI language model I cannot"));
        assert!(!accept_reply("broken \u{FFFD} text here"));
        assert!(accept_reply("I am fine, thanks."));
        assert!(accept_reply("Yes."));
        assert!(accept_reply("Okay."));
    }

    #[test]
    fn recent_window_is_six() {
        let recent = ["a", "b", "c", "d", "e", "f", "I am fine, thanks."];
        assert!(is_recent("I am fine, thanks.", &recent, 6));
        let older = ["I am fine, thanks.", "b", "c", "d", "e", "f", "g"];
        assert!(!is_recent("I am fine, thanks.", &older, 6));
    }
}
