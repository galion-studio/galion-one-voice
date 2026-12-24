//! Pack keys use the same Vosk-style fold as `horbm-prefix`: lowercase,
//! punctuation to space. Contractions are expanded and collapsed so
//! `i'm`, `im`, and `i m` meet the keys already on disk.

/// Lowercase `raw`, replace every non-alphanumeric character with a space,
/// and collapse whitespace. Matches `horbm_prefix::normalize`.
pub fn pack_normalize(raw: &str) -> String {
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

/// Distinct lookup keys for one raw line: pack fold, contraction-expanded,
/// and contraction-collapsed.
pub fn lookup_keys(raw: &str) -> Vec<String> {
    let base = pack_normalize(raw);
    if base.is_empty() {
        return Vec::new();
    }
    let expanded = expand_contractions(&base);
    let collapsed = collapse_contractions(&base);
    let mut keys = Vec::with_capacity(3);
    push_unique(&mut keys, base);
    push_unique(&mut keys, expanded);
    push_unique(&mut keys, collapsed);
    keys
}

fn push_unique(keys: &mut Vec<String>, key: String) {
    if !key.is_empty() && !keys.iter().any(|have| have == &key) {
        keys.push(key);
    }
}

/// `im` -> `i m`, `dont` -> `don t`. Ambiguous English words stay as typed.
pub fn expand_contractions(norm: &str) -> String {
    let mut out = Vec::new();
    for word in words(norm) {
        if let Some(expanded) = expand_token(word) {
            out.extend(expanded.split(' '));
        } else {
            out.push(word);
        }
    }
    out.join(" ")
}

/// `i m` -> `im`, `don t` -> `dont`.
pub fn collapse_contractions(norm: &str) -> String {
    let parts = words(norm);
    let mut out: Vec<&str> = Vec::with_capacity(parts.len());
    let mut i = 0usize;
    while i < parts.len() {
        if i + 1 < parts.len() {
            if let Some(joined) = collapse_pair(parts[i], parts[i + 1]) {
                out.push(joined);
                i += 2;
                continue;
            }
        }
        out.push(parts[i]);
        i += 1;
    }
    out.join(" ")
}

fn expand_token(word: &str) -> Option<&'static str> {
    Some(match word {
        "im" => "i m",
        "ive" => "i ve",
        "id" => return None, // "id" is also a noun
        "dont" => "don t",
        "cant" => "can t",
        "wont" => "won t",
        "isnt" => "isn t",
        "arent" => "aren t",
        "wasnt" => "wasn t",
        "werent" => "weren t",
        "hasnt" => "hasn t",
        "havent" => "haven t",
        "hadnt" => "hadn t",
        "doesnt" => "doesn t",
        "didnt" => "didn t",
        "wouldnt" => "wouldn t",
        "shouldnt" => "shouldn t",
        "couldnt" => "couldn t",
        "mustnt" => "mustn t",
        "youre" => "you re",
        "youve" => "you ve",
        "youll" => "you ll",
        "youd" => "you d",
        "theyre" => "they re",
        "theyve" => "they ve",
        "theyll" => "they ll",
        "theyd" => "they d",
        "weve" => "we ve",
        "thats" => "that s",
        "whats" => "what s",
        "whos" => "who s",
        "wheres" => "where s",
        "theres" => "there s",
        "heres" => "here s",
        "hows" => "how s",
        "lets" => "let s",
        "aint" => "ain t",
        _ => return None,
    })
}

fn collapse_pair(a: &str, b: &str) -> Option<&'static str> {
    Some(match (a, b) {
        ("i", "m") => "im",
        ("i", "ve") => "ive",
        ("i", "ll") => "ill",
        ("i", "d") => "id",
        ("don", "t") => "dont",
        ("can", "t") => "cant",
        ("won", "t") => "wont",
        ("isn", "t") => "isnt",
        ("aren", "t") => "arent",
        ("wasn", "t") => "wasnt",
        ("weren", "t") => "werent",
        ("hasn", "t") => "hasnt",
        ("haven", "t") => "havent",
        ("hadn", "t") => "hadnt",
        ("doesn", "t") => "doesnt",
        ("didn", "t") => "didnt",
        ("wouldn", "t") => "wouldnt",
        ("shouldn", "t") => "shouldnt",
        ("couldn", "t") => "couldnt",
        ("mustn", "t") => "mustnt",
        ("you", "re") => "youre",
        ("you", "ve") => "youve",
        ("you", "ll") => "youll",
        ("you", "d") => "youd",
        ("they", "re") => "theyre",
        ("they", "ve") => "theyve",
        ("they", "ll") => "theyll",
        ("they", "d") => "theyd",
        ("we", "re") => "were",
        ("we", "ve") => "weve",
        ("we", "ll") => "well",
        ("we", "d") => "wed",
        ("it", "s") => "its",
        ("that", "s") => "thats",
        ("what", "s") => "whats",
        ("who", "s") => "whos",
        ("where", "s") => "wheres",
        ("there", "s") => "theres",
        ("here", "s") => "heres",
        ("how", "s") => "hows",
        ("let", "s") => "lets",
        ("ain", "t") => "aint",
        ("he", "s") => "hes",
        ("she", "s") => "shes",
        ("he", "d") => "hed",
        ("she", "d") => "shed",
        _ => return None,
    })
}

/// Leading chat filler stripped before prefix lookup.
pub const LEADING_FILLER: &[&str] = &[
    "hey", "hi", "hello", "well", "um", "uh", "umm", "uhh", "so", "like", "okay", "ok", "yo", "ah",
    "oh", "hmm", "right", "anyway",
];

/// Trailing chat filler stripped with the suffix trim.
pub const TRAILING_FILLER: &[&str] = &["please", "lol", "haha", "though", "then", "too"];

pub fn strip_leading_filler(norm: &str) -> String {
    let mut parts = words(norm);
    while parts.len() > 1 && LEADING_FILLER.contains(&parts[0]) {
        parts.remove(0);
    }
    parts.join(" ")
}

pub fn strip_trailing_filler(norm: &str) -> String {
    let mut parts = words(norm);
    while parts.len() > 1 && TRAILING_FILLER.contains(&parts[parts.len() - 1]) {
        parts.pop();
    }
    parts.join(" ")
}

pub fn is_stopword(word: &str) -> bool {
    matches!(
        word,
        "a" | "an"
            | "the"
            | "i"
            | "you"
            | "me"
            | "my"
            | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "to"
            | "of"
            | "and"
            | "in"
            | "it"
            | "that"
            | "this"
            | "for"
            | "on"
            | "with"
            | "as"
            | "at"
            | "have"
            | "has"
            | "do"
            | "does"
            | "did"
            | "so"
            | "if"
            | "or"
            | "but"
            | "not"
            | "we"
            | "they"
            | "he"
            | "she"
            | "am"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pack_fold_matches_horbm_prefix() {
        assert_eq!(pack_normalize("Where's the kettle?!"), "where s the kettle");
        assert_eq!(pack_normalize("  Hello,  WORLD. "), "hello world");
        assert_eq!(pack_normalize("I'm fine"), "i m fine");
        assert_eq!(pack_normalize("don't"), "don t");
    }

    #[test]
    fn contractions_meet_in_the_middle() {
        let keys = lookup_keys("I'm fine");
        assert!(keys.iter().any(|k| k == "i m fine"));
        assert!(keys.iter().any(|k| k == "im fine"));
        let keys = lookup_keys("im fine");
        assert!(keys.iter().any(|k| k == "im fine"));
        assert!(keys.iter().any(|k| k == "i m fine"));
        let keys = lookup_keys("dont go");
        assert!(keys.iter().any(|k| k == "don t go"));
        let keys = lookup_keys("don't go");
        assert!(keys.iter().any(|k| k == "dont go"));
    }

    #[test]
    fn filler_strips_from_the_edges() {
        assert_eq!(strip_leading_filler("hey how are you"), "how are you");
        assert_eq!(strip_leading_filler("well um so hi"), "hi");
        assert_eq!(strip_trailing_filler("how are you please"), "how are you");
    }
}
