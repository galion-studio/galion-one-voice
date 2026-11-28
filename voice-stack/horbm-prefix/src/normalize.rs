//! Vosk-style text: lowercase, no punctuation, collapsed spaces.

/// Lowercase `raw`, replace every non-alphanumeric character with a space,
/// and collapse whitespace.
pub fn normalize(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut space = true;
    for ch in raw.chars() {
        if ch.is_alphanumeric() {
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            space = false;
        } else if !space {
            out.push(' ');
            space = true;
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Split a normalised string into words. Empty input yields no words.
pub fn words(norm: &str) -> Vec<&str> {
    if norm.is_empty() {
        Vec::new()
    } else {
        norm.split(' ').collect()
    }
}

/// Normalise, then split.
pub fn normalize_words(raw: &str) -> Vec<String> {
    let norm = normalize(raw);
    words(&norm).into_iter().map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowers_and_strips_punctuation() {
        assert_eq!(normalize("Where's the kettle?!"), "where s the kettle");
        assert_eq!(normalize("  Hello,  WORLD. "), "hello world");
        assert_eq!(normalize("_comma_ is gone"), "comma is gone");
        assert_eq!(normalize(""), "");
    }

    #[test]
    fn keeps_digits() {
        assert_eq!(normalize("Room 12B"), "room 12b");
    }
}
