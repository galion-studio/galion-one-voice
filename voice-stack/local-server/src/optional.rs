// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Optional pieces of the 7881 server.
//!
//! A piece turns on when its file is already on disk or the operator named
//! it. A missing file stays off and [`Part`] says why. Nothing here downloads,
//! binds a port, or writes a knowledge card.

use std::path::{Path, PathBuf};

use crate::host::HostConfig;
use crate::mouth::{self, Choice};

/// One row of `GET /health` `optional`.
#[derive(Clone, Debug)]
pub struct Part {
    pub name: &'static str,
    pub state: &'static str,
    pub reason: String,
}

impl Part {
    fn new(name: &'static str, state: &'static str, reason: impl Into<String>) -> Self {
        let state = if state == "on" { "on" } else { "off" };
        Self {
            name,
            state,
            reason: reason.into(),
        }
    }
}

/// A file the process may load. `path` is set only when `state` is `on`.
#[derive(Clone, Debug)]
pub struct Gate {
    pub state: &'static str,
    pub reason: String,
    pub path: Option<PathBuf>,
}

impl Gate {
    fn on(path: PathBuf, reason: impl Into<String>) -> Self {
        Self {
            state: "on",
            reason: reason.into(),
            path: Some(path),
        }
    }

    fn off(reason: impl Into<String>) -> Self {
        Self {
            state: "off",
            reason: reason.into(),
            path: None,
        }
    }
}

/// What this process actually selected. The report does not open models.
pub struct Facts<'a> {
    pub duplex: bool,
    pub mouth: &'a str,
    pub prefix: &'a Gate,
    pub replies: &'a Gate,
    pub replies_count: u64,
    pub vosk: &'a Gate,
    pub vosk_lib: &'a Gate,
    pub learn_on: bool,
    pub learn_why: &'a str,
    pub remember_on: bool,
    pub remember_why: &'a str,
    pub dev: bool,
    pub require_session: bool,
    pub eot_ms: u32,
    pub voice_ref: &'a str,
    pub native_mouth: bool,
}

pub fn sentence_pause_ms() -> u32 {
    let raw = std::env::var("GALION_EOT_SILENCE_MS").unwrap_or_default();
    let parsed: u32 = raw
        .trim()
        .parse()
        .unwrap_or(horbm_duplex_poc::SENTENCE_PAUSE_MS);
    horbm_duplex_poc::snap_sentence_ms(parsed)
}

pub fn native_mouth_selected() -> bool {
    match std::env::var("GALION_MOUTH") {
        Ok(raw) => matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "native" | "horbm" | "text"
        ),
        Err(_) => false,
    }
}

/// Half-duplex library entry. Prefix and replies are not loaded here.
pub fn library_report(duplex: bool, require_session: bool, voice_ref: &str) -> Vec<Part> {
    let (learn_on, learn_why, remember_on, remember_why, dev) =
        match HostConfig::resolve_process(false) {
            Ok(cfg) => (
                cfg.learn.granted,
                cfg.learn.source.clone(),
                cfg.remember.granted,
                cfg.remember.source.clone(),
                cfg.dev,
            ),
            Err(err) => (false, err.clone(), false, err, false),
        };
    let prefix = Gate::off("not loaded on this entry point");
    let replies = find_replies();
    let vosk = find_vosk();
    let vosk_lib = find_vosk_lib();
    report(&Facts {
        duplex,
        mouth: "half-duplex",
        prefix: &prefix,
        replies: &replies,
        replies_count: 0,
        vosk: &vosk,
        vosk_lib: &vosk_lib,
        learn_on,
        learn_why: &learn_why,
        remember_on,
        remember_why: &remember_why,
        dev,
        require_session,
        eot_ms: sentence_pause_ms(),
        voice_ref,
        native_mouth: native_mouth_selected(),
    })
}

pub fn report(facts: &Facts<'_>) -> Vec<Part> {
    let data = mouth_data_dir();
    let mut parts = Vec::with_capacity(22);
    parts.push(Part::new(
        "duplex",
        if facts.duplex { "on" } else { "off" },
        if facts.duplex {
            "default mic loop"
        } else {
            "--half-duplex"
        },
    ));
    parts.push(Part::new(
        "half_duplex",
        if facts.duplex { "off" } else { "on" },
        if facts.duplex {
            "duplex is the default"
        } else {
            "--half-duplex"
        },
    ));
    parts.push(Part::new(
        "prefix_index",
        facts.prefix.state,
        facts.prefix.reason.clone(),
    ));
    parts.push(Part::new(
        "convo_replies",
        facts.replies.state,
        if facts.replies.state == "on" {
            format!(
                "{} ({} utterances)",
                facts.replies.reason, facts.replies_count
            )
        } else {
            facts.replies.reason.clone()
        },
    ));
    parts.push(Part::new(
        "vosk",
        facts.vosk.state,
        facts.vosk.reason.clone(),
    ));
    parts.push(lgraph_part(facts.vosk));
    parts.push(Part::new(
        "vosk_lib",
        facts.vosk_lib.state,
        facts.vosk_lib.reason.clone(),
    ));
    parts.push(voice_part(
        "piper_voice",
        facts.duplex && facts.mouth == "piper",
        &piper_files(&data),
        facts.mouth,
        "horbm-poc/m1-mouth/scripts/fetch-voice.sh",
    ));
    parts.push(voice_part(
        "matcha",
        facts.duplex && facts.mouth == "matcha",
        &matcha_files(&data),
        facts.mouth,
        "horbm-poc/m1-mouth/scripts/fetch-matcha.sh",
    ));
    parts.push(Part::new(
        "stub_mouth",
        if facts.mouth == "stub" { "on" } else { "off" },
        if facts.mouth == "stub" {
            "--mouth stub".to_string()
        } else {
            "pass --mouth stub; the tone is not the live mouth".to_string()
        },
    ));
    parts.push(Part::new(
        "chimera",
        "off",
        "7881 accepts piper, matcha, or stub",
    ));
    parts.push(native_part(facts));
    parts.push(Part::new(
        "piper_feature",
        if cfg!(feature = "piper") { "on" } else { "off" },
        if cfg!(feature = "piper") {
            "built with --features piper for the half-duplex CPU mouth"
        } else {
            "default build; duplex sherpa Piper does not use this feature"
        },
    ));
    parts.push(clone_part(facts.duplex, facts.mouth));
    parts.push(silero_part(facts.duplex));
    parts.push(barge_part());
    parts.push(Part::new(
        "learn",
        if facts.learn_on { "on" } else { "off" },
        facts.learn_why,
    ));
    parts.push(Part::new(
        "remember",
        if facts.remember_on { "on" } else { "off" },
        facts.remember_why,
    ));
    parts.push(Part::new(
        "dev_profile",
        if facts.dev { "on" } else { "off" },
        if facts.dev {
            "GALION_HORBM_PROFILE=dev or --profile dev"
        } else {
            "profile is off; learn and remember stay deny unless set to grant"
        },
    ));
    parts.push(Part::new(
        "require_session",
        if facts.require_session { "on" } else { "off" },
        if facts.require_session {
            "GALION_REQUIRE_SESSION=1"
        } else {
            "GALION_REQUIRE_SESSION is not 1"
        },
    ));
    parts.push(Part::new(
        "voice_ref",
        if facts.voice_ref == "set" {
            "on"
        } else {
            "off"
        },
        format!("GALION_VOICE_REF is {}", facts.voice_ref),
    ));
    parts.push(Part::new(
        "eot_silence",
        "on",
        format!(
            "{} ms finished-line pause (GALION_EOT_SILENCE_MS, default 240, clamped 160-720; fillers stay at 640)",
            facts.eot_ms
        ),
    ));
    parts.push(knowledge_part());
    parts
}

pub fn find_prefix() -> Gate {
    find_named(
        "GALION_PREFIX_INDEX",
        "prefix.fst",
        index_dirs(),
        |path| prefix_file(path).is_some(),
        |path| {
            prefix_file(path)
                .map(|fst| format!("found {}", fst.display()))
                .unwrap_or_else(|| format!("found {}", path.display()))
        },
    )
}

/// Conversational replies stay off. The files are other people's lines
/// and the built pack mixes non-commercial dialogue. This does not look
/// for `replies.fst`. `GALION_CONVO_REPLIES` is ignored.
pub fn find_replies() -> Gate {
    Gate::off("off (not spoken: other people's lines, NC data)")
}

/// Text-chat path only. Looks for local `replies.fst` and `replies.pack`.
/// The 7881 duplex loop still uses [`find_replies`] and stays silent.
pub fn find_replies_chat() -> Gate {
    find_named(
        "GALION_CONVO_REPLIES",
        "replies.fst and replies.pack",
        index_dirs(),
        replies_ready,
        |path| format!("found {}", reply_dir_of(path).display()),
    )
}

fn reply_dir_of(path: &Path) -> PathBuf {
    horbm_prefix::replies::reply_dir(path)
}

fn replies_ready(path: &Path) -> bool {
    let dir = reply_dir_of(path);
    dir.join("replies.fst").is_file() && dir.join("replies.pack").is_file()
}

pub fn find_vosk() -> Gate {
    if let Some(explicit) = nonempty_var("GALION_VOSK_MODEL") {
        let path = PathBuf::from(&explicit);
        if model_ok(&path) {
            return Gate::on(
                path.clone(),
                format!("GALION_VOSK_MODEL={}", path.display()),
            );
        }
        return Gate::off(format!(
            "GALION_VOSK_MODEL={explicit} is missing am/final.mdl or conf/model.conf"
        ));
    }
    if let Ok(path) = galion_sam_asr::find_vosk_model() {
        return Gate::on(path.clone(), format!("found {}", path.display()));
    }
    let mut tried = Vec::new();
    for path in small_models() {
        tried.push(path.display().to_string());
        if model_ok(&path) {
            return Gate::on(
                path.clone(),
                format!("found small model {}", path.display()),
            );
        }
    }
    for path in lgraph_models() {
        if model_ok(&path) {
            return Gate::on(
                path.clone(),
                format!("small model not found; using {}", path.display()),
            );
        }
    }
    Gate::off(format!(
        "no vosk model (am/final.mdl and conf/model.conf). looked in {}",
        tried.join(", ")
    ))
}

pub fn find_vosk_lib() -> Gate {
    if let Some(explicit) = nonempty_var("GALION_VOSK_LIB") {
        let path = PathBuf::from(&explicit);
        if path.is_file() {
            return Gate::on(path.clone(), format!("GALION_VOSK_LIB={}", path.display()));
        }
        return Gate::off(format!("GALION_VOSK_LIB={explicit} is not a file"));
    }
    if let Some(path) = galion_sam_asr::find_vosk_lib() {
        return Gate::on(path.clone(), format!("found {}", path.display()));
    }
    for root in repo_roots() {
        let path = root.join("weights/asr/libvosk/libvosk.so");
        if path.is_file() {
            return Gate::on(path.clone(), format!("found {}", path.display()));
        }
    }
    Gate::off("no libvosk file; the ear still tries the name libvosk.so")
}

fn lgraph_part(vosk: &Gate) -> Part {
    let selected = vosk
        .path
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_default();
    if selected.contains("0.22-lgraph") {
        return Part::new("vosk_lgraph", "on", format!("in use at {selected}"));
    }
    for path in lgraph_models() {
        if model_ok(&path) {
            return Part::new(
                "vosk_lgraph",
                "off",
                format!(
                    "on disk at {}; the small model stays the default until GALION_VOSK_MODEL points here",
                    path.display()
                ),
            );
        }
    }
    Part::new(
        "vosk_lgraph",
        "off",
        "not downloaded; sh horbm-poc/scripts/fetch-vosk-lgraph.sh",
    )
}

fn native_part(facts: &Facts<'_>) -> Part {
    if !facts.native_mouth {
        return Part::new(
            "native_mouth",
            "off",
            "GALION_MOUTH is not native, horbm, or text",
        );
    }
    if facts.duplex {
        return Part::new(
            "native_mouth",
            "off",
            "GALION_MOUTH=native is the half-duplex text mouth; duplex keeps its audio mouth",
        );
    }
    Part::new(
        "native_mouth",
        "on",
        "half-duplex text on the socket, no PCM",
    )
}

fn clone_part(duplex: bool, mouth: &str) -> Part {
    let choice = mouth::decide(&mouth::read_input());
    if duplex {
        let extra = match choice {
            Choice::S711 { .. } => " cuda clone env is set and applies only to half-duplex",
            Choice::Piper { .. } => "",
        };
        return Part::new(
            "s711_clone",
            "off",
            format!("duplex mouth is {mouth}; s711 needs cuda and is not this loop{extra}"),
        );
    }
    match choice {
        Choice::S711 { .. } => Part::new(
            "s711_clone",
            "on",
            "half-duplex GALION_VOICE_DEVICE=cuda with a local reference and checkpoint",
        ),
        Choice::Piper { clone_status, .. } => Part::new(
            "s711_clone",
            "off",
            format!("half-duplex kept the CPU mouth ({clone_status})"),
        ),
    }
}

fn barge_part() -> Part {
    let status = horbm_duplex_poc::detector_status();
    Part::new("barge_ear", "on", status.reason)
}

fn silero_part(duplex: bool) -> Part {
    if duplex {
        return Part::new(
            "silero_vad",
            "off",
            "half-duplex child is off; duplex reports barge_ear",
        );
    }
    match nonempty_var("GALION_VAD_BIN") {
        Some(bin) if Path::new(&bin).is_file() => {
            Part::new("silero_vad", "on", format!("child {bin}"))
        }
        Some(bin) => Part::new(
            "silero_vad",
            "off",
            format!("GALION_VAD_BIN={bin} is not a file; energy gate"),
        ),
        None => Part::new("silero_vad", "off", "GALION_VAD_BIN unset; energy gate"),
    }
}

fn knowledge_part() -> Part {
    let dir = crate::brain::knowledge_dir();
    if dir.is_dir() {
        let how = if nonempty_var("GALION_HORBM_KNOWLEDGE").is_some() {
            "GALION_HORBM_KNOWLEDGE"
        } else {
            "fallback directory"
        };
        Part::new("knowledge", "on", format!("{how} {}", dir.display()))
    } else {
        Part::new("knowledge", "off", format!("missing {}", dir.display()))
    }
}

struct VoiceFiles {
    ready: bool,
    model: PathBuf,
}

fn voice_part(
    name: &'static str,
    selected: bool,
    files: &VoiceFiles,
    mouth: &str,
    fetch: &str,
) -> Part {
    if selected && files.ready {
        return Part::new(name, "on", format!("files at {}", files.model.display()));
    }
    if selected {
        return Part::new(
            name,
            "off",
            format!("missing {}; run {fetch}", files.model.display()),
        );
    }
    if files.ready {
        Part::new(name, "off", format!("files present; this mouth is {mouth}"))
    } else {
        Part::new(
            name,
            "off",
            format!(
                "not selected and missing {}; run {fetch}",
                files.model.display()
            ),
        )
    }
}

fn piper_files(data: &Path) -> VoiceFiles {
    let model = data.join("piper/vits-piper-en_US-ljspeech-medium/en_US-ljspeech-medium.onnx");
    let tokens = data.join("piper/vits-piper-en_US-ljspeech-medium/tokens.txt");
    let lexicon = data.join("piper/lexicon-en-us.txt");
    VoiceFiles {
        ready: model.is_file() && tokens.is_file() && lexicon.is_file(),
        model,
    }
}

fn matcha_files(data: &Path) -> VoiceFiles {
    let model = data.join("matcha/matcha-icefall-en_US-ljspeech/model-steps-3.onnx");
    let tokens = data.join("matcha/matcha-icefall-en_US-ljspeech/tokens.txt");
    let lexicon = data.join("piper/lexicon-en-us.txt");
    let vocoder = data.join("matcha/vocos-22khz-univ.onnx");
    VoiceFiles {
        ready: model.is_file() && tokens.is_file() && lexicon.is_file() && vocoder.is_file(),
        model,
    }
}

/// Same directory `m1-mouth` uses: `HORBM_DATA`, else `horbm-poc/data`.
pub fn mouth_data_dir() -> PathBuf {
    if let Some(dir) = nonempty_var("HORBM_DATA") {
        return PathBuf::from(dir);
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../horbm-poc/data")
}

fn find_named(
    var: &str,
    label: &str,
    candidates: Vec<PathBuf>,
    ready: impl Fn(&Path) -> bool,
    why: impl Fn(&Path) -> String,
) -> Gate {
    if let Some(explicit) = nonempty_var(var) {
        let path = PathBuf::from(&explicit);
        if ready(&path) {
            return Gate::on(path.clone(), format!("{var}={}", path.display()));
        }
        return Gate::off(format!("{var}={explicit} has no {label}"));
    }
    let mut tried = Vec::new();
    for path in candidates {
        tried.push(path.display().to_string());
        if ready(&path) {
            return Gate::on(path.clone(), why(&path));
        }
    }
    Gate::off(format!(
        "{var} unset and no {label}. looked in {}",
        tried.join(", ")
    ))
}

fn prefix_file(path: &Path) -> Option<PathBuf> {
    if path.is_file() && path.file_name().and_then(|name| name.to_str()) == Some("prefix.fst") {
        return Some(path.to_path_buf());
    }
    let fst = if path.is_dir() {
        path.join("prefix.fst")
    } else if path.extension().and_then(|ext| ext.to_str()) == Some("fst") {
        path.to_path_buf()
    } else {
        path.join("prefix.fst")
    };
    if fst.is_file() {
        Some(fst)
    } else {
        None
    }
}

fn model_ok(path: &Path) -> bool {
    path.is_dir() && path.join("am/final.mdl").is_file() && path.join("conf/model.conf").is_file()
}

fn index_dirs() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    push(&mut out, manifest.join("../horbm-prefix/index"));
    for root in repo_roots() {
        push(&mut out, root.join("voice-stack/horbm-prefix/index"));
        push(&mut out, root.join("horbm-prefix/index"));
    }
    push(
        &mut out,
        PathBuf::from("/mnt/g/galion/work/horbm-prefix/index"),
    );
    push(
        &mut out,
        PathBuf::from("/mnt/g/galion/work/voice-stack/horbm-prefix/index"),
    );
    out
}

fn small_models() -> Vec<PathBuf> {
    named_models("vosk-model-small-en-us-0.15")
}

fn lgraph_models() -> Vec<PathBuf> {
    named_models("vosk-model-en-us-0.22-lgraph")
}

fn named_models(name: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in repo_roots() {
        push(&mut out, root.join("weights/asr").join(name));
        push(&mut out, root.join("horbm-poc/data/asr").join(name));
    }
    push(&mut out, mouth_data_dir().join("asr").join(name));
    out
}

fn repo_roots() -> Vec<PathBuf> {
    let mut out = Vec::new();
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    if let Some(repo) = manifest.parent().and_then(|parent| parent.parent()) {
        push(&mut out, repo.to_path_buf());
    }
    if let Ok(cwd) = std::env::current_dir() {
        push(&mut out, cwd.clone());
        if let Some(parent) = cwd.parent() {
            push(&mut out, parent.to_path_buf());
            if let Some(above) = parent.parent() {
                push(&mut out, above.to_path_buf());
            }
        }
    }
    push(&mut out, PathBuf::from("/mnt/g/galion/work"));
    out
}

fn push(out: &mut Vec<PathBuf>, path: PathBuf) {
    if !out.iter().any(|have| have == &path) {
        out.push(path);
    }
}

fn nonempty_var(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversational_replies_stay_off_even_when_the_files_exist() {
        let gate = find_replies();
        assert_eq!(gate.state, "off");
        assert!(gate.path.is_none());
        assert_eq!(
            gate.reason,
            "off (not spoken: other people's lines, NC data)"
        );
        let parts = report(&Facts {
            duplex: true,
            mouth: "piper",
            prefix: &Gate::off("prefix stays a separate piece"),
            replies: &gate,
            replies_count: 0,
            vosk: &Gate::off("not this test"),
            vosk_lib: &Gate::off("not this test"),
            learn_on: false,
            learn_why: "deny",
            remember_on: false,
            remember_why: "deny",
            dev: false,
            require_session: false,
            eot_ms: 640,
            voice_ref: "unset",
            native_mouth: false,
        });
        let convo = parts
            .iter()
            .find(|part| part.name == "convo_replies")
            .unwrap();
        assert_eq!(convo.state, "off");
        assert_eq!(
            convo.reason,
            "off (not spoken: other people's lines, NC data)"
        );
    }
}
