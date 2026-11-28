// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Optional voice-stack pieces that turn on when their files are on disk.
//!
//! A missing file stays off. Nothing here downloads, and nothing here
//! invents audio. Matcha stays off while the Piper voice files are present:
//! that is the mouth the live server already speaks with. Matcha turns on
//! only when Piper is missing and the Matcha files are there.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceStatus {
    pub data: PathBuf,
    pub piper_ready: bool,
    pub matcha_ready: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoskLocate {
    pub model: Option<PathBuf>,
    /// `Some` is an explicit library path. `None` lets the ear search.
    pub lib: Option<PathBuf>,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoiceFlags {
    pub asr_detail: String,
    pub matcha: String,
    pub matcha_detail: String,
    pub barge_in: String,
    pub barge_in_detail: String,
}

/// `HORBM_DATA`, or `horbm-poc/data` next to the mouth crate.
pub fn data_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("HORBM_DATA") {
        let dir = dir.trim();
        if !dir.is_empty() {
            return PathBuf::from(dir);
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../horbm-poc/data")
}

pub fn voice_files_status() -> VoiceStatus {
    voice_status_at(&data_dir())
}

pub fn voice_status_at(data: &Path) -> VoiceStatus {
    let lexicon = data.join("piper/lexicon-en-us.txt");
    let piper_model =
        data.join("piper/vits-piper-en_US-ljspeech-medium/en_US-ljspeech-medium.onnx");
    let piper_tokens = data.join("piper/vits-piper-en_US-ljspeech-medium/tokens.txt");
    let matcha_model = data.join("matcha/matcha-icefall-en_US-ljspeech/model-steps-3.onnx");
    let matcha_tokens = data.join("matcha/matcha-icefall-en_US-ljspeech/tokens.txt");
    let vocos = data.join("matcha/vocos-22khz-univ.onnx");
    VoiceStatus {
        piper_ready: piper_model.is_file() && piper_tokens.is_file() && lexicon.is_file(),
        matcha_ready: matcha_model.is_file()
            && matcha_tokens.is_file()
            && lexicon.is_file()
            && vocos.is_file(),
        data: data.to_path_buf(),
    }
}

/// Piper when its files are present. Matcha when only those files are present.
/// Piper again when neither is present, so the mouth error names the Piper files.
pub fn default_duplex_mouth(status: &VoiceStatus) -> &'static str {
    if status.piper_ready {
        "piper"
    } else if status.matcha_ready {
        "matcha"
    } else {
        "piper"
    }
}

pub fn flags(mouth: &str, barge_on: bool, barge_off_why: &str, asr_detail: String) -> VoiceFlags {
    let status = voice_files_status();
    let (matcha, matcha_detail) = matcha_fields(mouth, &status);
    let (barge_in, barge_in_detail) = if barge_on {
        (
            "on".to_string(),
            "on (duplex barge gate; the page does not ask the browser to cancel echo)".to_string(),
        )
    } else {
        ("off".to_string(), format!("off ({barge_off_why})"))
    };
    VoiceFlags {
        asr_detail,
        matcha,
        matcha_detail,
        barge_in,
        barge_in_detail,
    }
}

fn matcha_fields(mouth: &str, status: &VoiceStatus) -> (String, String) {
    let data = status.data.display().to_string();
    if mouth == "matcha" && status.matcha_ready {
        return ("on".to_string(), format!("on (matcha files under {data})"));
    }
    if mouth == "matcha" {
        return (
            "off".to_string(),
            format!("off (mouth is matcha but files are missing under {data})"),
        );
    }
    if status.matcha_ready && status.piper_ready {
        return (
            "off".to_string(),
            format!("off (files present under {data}; piper is the mouth; pass --mouth matcha)"),
        );
    }
    if status.matcha_ready {
        return (
            "off".to_string(),
            format!("off (files present under {data}; this pipe is not matcha)"),
        );
    }
    (
        "off".to_string(),
        format!("off (matcha files missing under {data})"),
    )
}

pub fn locate_vosk() -> VoskLocate {
    let env = std::env::var("GALION_VOSK_MODEL").ok();
    let env_set = env
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    if env_set.is_some() {
        let mut found = locate_vosk_from(env_set, &[]);
        found.lib = locate_lib();
        return found;
    }
    let mut autos = Vec::new();
    if let Ok(path) = galion_sam_asr::find_vosk_model() {
        autos.push(path);
    }
    let data = data_dir();
    autos.push(data.join("asr/vosk-model-small-en-us-0.15"));
    autos.push(data.join("asr/vosk-model-en-us-0.22-lgraph"));
    let mut found = locate_vosk_from(None, &autos);
    found.lib = locate_lib();
    found
}

pub fn locate_vosk_from(env_model: Option<&str>, autos: &[PathBuf]) -> VoskLocate {
    if let Some(raw) = env_model.map(str::trim).filter(|text| !text.is_empty()) {
        let path = PathBuf::from(raw);
        if model_ok(&path) {
            return VoskLocate {
                detail: format!("on (GALION_VOSK_MODEL={})", path.display()),
                model: Some(path),
                lib: None,
            };
        }
        return VoskLocate {
            model: None,
            lib: None,
            detail: format!(
                "off (GALION_VOSK_MODEL={raw} is missing am/final.mdl or conf/model.conf)"
            ),
        };
    }
    for path in autos {
        if model_ok(path) {
            let detail = if path.ends_with("vosk-model-en-us-0.22-lgraph") {
                format!("on (auto {}; small model was not on disk)", path.display())
            } else {
                format!("on (auto {})", path.display())
            };
            return VoskLocate {
                model: Some(path.clone()),
                lib: None,
                detail,
            };
        }
    }
    VoskLocate {
        model: None,
        lib: None,
        detail: "off (no Vosk model; set GALION_VOSK_MODEL or run horbm-poc/scripts/fetch-all-optional.sh)".into(),
    }
}

fn locate_lib() -> Option<PathBuf> {
    if let Ok(raw) = std::env::var("GALION_VOSK_LIB") {
        let raw = raw.trim();
        if !raw.is_empty() {
            return Some(PathBuf::from(raw));
        }
    }
    galion_sam_asr::find_vosk_lib()
}

fn model_ok(path: &Path) -> bool {
    path.join("am/final.mdl").is_file() && path.join("conf/model.conf").is_file()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn scratch(name: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("galion-optional-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"x").unwrap();
    }

    fn model_tree(root: &Path) {
        touch(&root.join("am/final.mdl"));
        touch(&root.join("conf/model.conf"));
    }

    #[test]
    fn empty_data_dir_keeps_both_mouths_off() {
        let dir = scratch("empty");
        let status = voice_status_at(&dir);
        assert!(!status.piper_ready);
        assert!(!status.matcha_ready);
        assert_eq!(default_duplex_mouth(&status), "piper");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn piper_files_win_over_matcha_files() {
        let dir = scratch("both");
        touch(&dir.join("piper/lexicon-en-us.txt"));
        touch(&dir.join("piper/vits-piper-en_US-ljspeech-medium/en_US-ljspeech-medium.onnx"));
        touch(&dir.join("piper/vits-piper-en_US-ljspeech-medium/tokens.txt"));
        touch(&dir.join("matcha/matcha-icefall-en_US-ljspeech/model-steps-3.onnx"));
        touch(&dir.join("matcha/matcha-icefall-en_US-ljspeech/tokens.txt"));
        touch(&dir.join("matcha/vocos-22khz-univ.onnx"));
        let status = voice_status_at(&dir);
        assert!(status.piper_ready);
        assert!(status.matcha_ready);
        assert_eq!(default_duplex_mouth(&status), "piper");
        let flags = {
            // flags() reads HORBM_DATA, so check the mouth fields directly.
            let (state, detail) = matcha_fields("piper", &status);
            (state, detail)
        };
        assert_eq!(flags.0, "off");
        assert!(flags.1.contains("pass --mouth matcha"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn matcha_is_the_mouth_when_piper_files_are_missing() {
        let dir = scratch("matcha");
        touch(&dir.join("piper/lexicon-en-us.txt"));
        touch(&dir.join("matcha/matcha-icefall-en_US-ljspeech/model-steps-3.onnx"));
        touch(&dir.join("matcha/matcha-icefall-en_US-ljspeech/tokens.txt"));
        touch(&dir.join("matcha/vocos-22khz-univ.onnx"));
        let status = voice_status_at(&dir);
        assert!(!status.piper_ready);
        assert!(status.matcha_ready);
        assert_eq!(default_duplex_mouth(&status), "matcha");
        let (state, detail) = matcha_fields("matcha", &status);
        assert_eq!(state, "on");
        assert!(detail.starts_with("on (matcha files under "));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_explicit_vosk_path_is_not_replaced() {
        let auto = scratch("auto-model");
        model_tree(&auto);
        let missing = scratch("missing-model");
        let found = locate_vosk_from(Some(missing.to_str().unwrap()), &[auto.clone()]);
        assert!(found.model.is_none());
        assert!(found.detail.contains("missing am/final.mdl"));
        let _ = fs::remove_dir_all(&auto);
        let _ = fs::remove_dir_all(&missing);
    }

    #[test]
    fn the_first_model_on_disk_is_used_when_the_env_is_unset() {
        let small = scratch("small-model");
        model_tree(&small);
        let lgraph = scratch("lgraph-model");
        let found = locate_vosk_from(
            None,
            &[small.clone(), lgraph.join("vosk-model-en-us-0.22-lgraph")],
        );
        assert_eq!(found.model.as_deref(), Some(small.as_path()));
        assert!(found.detail.starts_with("on (auto "));
        let _ = fs::remove_dir_all(&small);
    }

    #[test]
    fn lgraph_is_used_only_when_the_small_model_is_absent() {
        let root = scratch("lgraph-only");
        let lgraph = root.join("vosk-model-en-us-0.22-lgraph");
        model_tree(&lgraph);
        let found = locate_vosk_from(
            None,
            &[root.join("vosk-model-small-en-us-0.15"), lgraph.clone()],
        );
        assert_eq!(found.model.as_deref(), Some(lgraph.as_path()));
        assert!(found.detail.contains("small model was not on disk"));
        let _ = fs::remove_dir_all(&root);
    }
}
