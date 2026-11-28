//! CMUdict for the CHIMERA mouth. The file is gitignored. A missing file is
//! letter-to-sound, not an error.

use std::path::PathBuf;

use s2_speak::decode_dict;

/// First dictionary file that exists.
///
/// Order: `GALION_CMUDICT`, `S2_CMUDICT`, `$HORBM_DATA/cmudict.txt.gz`,
/// `$HORBM_DATA/s2-speak/data/cmudict.txt.gz`, then the usual repo paths.
pub fn cmudict_path() -> Option<PathBuf> {
    for path in candidates() {
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

/// Decoded dictionary text. `Err` when no file exists or the bytes are not
/// gzip or utf-8.
pub fn load_cmudict() -> Result<String, String> {
    let path = cmudict_path().ok_or_else(|| {
        "cmudict.txt.gz missing (GALION_CMUDICT, S2_CMUDICT, HORBM_DATA, or horbm-poc/s2-speak/data)".to_string()
    })?;
    let bytes = std::fs::read(&path).map_err(|err| format!("{}: {err}", path.display()))?;
    decode_dict(&bytes).map_err(|err| format!("{}: {err}", path.display()))
}

fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    for key in ["GALION_CMUDICT", "S2_CMUDICT"] {
        if let Ok(raw) = std::env::var(key) {
            let raw = raw.trim();
            if !raw.is_empty() {
                out.push(PathBuf::from(raw));
            }
        }
    }
    out.push(PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../s2-speak/data/cmudict.txt.gz"
    )));
    if let Ok(root) = std::env::var("HORBM_DATA") {
        let root = PathBuf::from(root.trim());
        if !root.as_os_str().is_empty() {
            out.push(root.join("cmudict.txt.gz"));
            out.push(root.join("s2-speak/data/cmudict.txt.gz"));
        }
    }
    for rel in [
        "horbm-poc/s2-speak/data/cmudict.txt.gz",
        "horbm-poc/data/cmudict.txt.gz",
        "s2-speak/data/cmudict.txt.gz",
        "data/cmudict.txt.gz",
    ] {
        out.push(PathBuf::from(rel));
    }
    out
}
