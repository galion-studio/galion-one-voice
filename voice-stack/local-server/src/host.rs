// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Dev profile, absolute data paths, the session seal, and the turn log.
//!
//! Resolved once at startup into [`HostConfig`]. The running server does not
//! call [`std::env::set_var`]. Learn and remember reach the brain as the flag
//! [`galion_sam_horbm::CardEngine::open_with_remember`] already takes, and as
//! [`horbm::LearnConfig::from_flags`] / [`horbm::RetrievalConfig::from_flags`].
//! Library defaults stay deny. Only this host profile grants.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{SystemTime, UNIX_EPOCH};

use horbm::{ClauseSource, LearnConfig, LearnPass, RetrievalConfig, SessionSeal};

use crate::brain::HorbmMind;
use crate::reply::{ReplyEngine, TurnOut};

/// Shipped development profile. Parsed only when development mode is selected.
const SHIPPED_PROFILE: &str = include_str!("../dev.env");

/// Default turn log size before rotation.
pub const DEFAULT_TURN_LOG_CAP: u64 = 8 * 1024 * 1024;
/// Rotated files kept beside the live log: `.1` … `.5`.
pub const DEFAULT_TURN_LOG_KEEP: usize = 5;
const LOG_BOUND: usize = 64;

/// One consent bit after startup resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Consent {
    pub granted: bool,
    /// The word passed to `from_flags`. Only `grant` is granted.
    pub word: String,
    /// Logged at startup. Names the flag and where the word came from.
    pub source: String,
}

/// Paths and grants for one process. Owned. Not read from the environment again.
#[derive(Clone, Debug)]
pub struct HostConfig {
    pub dev: bool,
    pub learn: Consent,
    pub remember: Consent,
    pub data_root: PathBuf,
    pub memory_dir: PathBuf,
    pub learn_pack: PathBuf,
    pub diary_path: PathBuf,
    pub turn_log: PathBuf,
    pub turn_log_cap: u64,
    pub turn_log_keep: usize,
    /// Built with [`RetrievalConfig::from_flags`] and logged at startup.
    /// The card engine opens its retrieval thread from `remember.word`,
    /// not from the process environment. This host does not spawn a second
    /// thread and does not rewrite that environment.
    pub retrieval: RetrievalConfig,
    pub learn_config: LearnConfig,
}

/// Inputs for [`HostConfig::resolve`]. Borrowed so tests pass values in.
#[derive(Clone, Copy, Debug)]
pub struct HostSources<'a> {
    pub dev: bool,
    pub learn: Option<&'a str>,
    pub remember: Option<&'a str>,
    pub memory_dir: Option<&'a str>,
    pub data_root: Option<&'a str>,
    pub learn_pack: Option<&'a str>,
    pub turn_log: Option<&'a str>,
    pub turn_log_cap: Option<&'a str>,
    /// `dev.env` text. Ignored unless [`Self::dev`] is set.
    pub profile_text: Option<&'a str>,
    pub xdg_data_home: Option<&'a str>,
    pub home: Option<&'a str>,
}

impl HostConfig {
    /// Operator environment, then `--profile dev` when `cli_dev` is set.
    /// Reads each variable once. Does not write the environment.
    pub fn resolve_process(cli_dev: bool) -> Result<Self, String> {
        let profile = std::env::var("GALION_HORBM_PROFILE").ok();
        let learn = std::env::var("GALION_HORBM_LEARN").ok();
        let remember = std::env::var("GALION_HORBM_REMEMBER").ok();
        let memory_dir = std::env::var("GALION_HORBM_MEMORY_DIR").ok();
        let data_root = std::env::var("GALION_HORBM_DATA_ROOT").ok();
        let learn_pack = std::env::var("GALION_HORBM_LEARN_PACK").ok();
        let turn_log = std::env::var("GALION_HORBM_TURN_LOG").ok();
        let turn_log_cap = std::env::var("GALION_HORBM_TURN_LOG_CAP").ok();
        let xdg = std::env::var("XDG_DATA_HOME").ok();
        let home = std::env::var("HOME").ok();
        let profile_name = nonempty(profile.as_deref());
        if let Some(name) = profile_name {
            if name != "dev" && !cli_dev {
                return Err(format!("unknown profile {name}"));
            }
        }
        let dev = cli_dev || profile_name == Some("dev");
        Self::resolve(HostSources {
            dev,
            learn: learn.as_deref(),
            remember: remember.as_deref(),
            memory_dir: memory_dir.as_deref(),
            data_root: data_root.as_deref(),
            learn_pack: learn_pack.as_deref(),
            turn_log: turn_log.as_deref(),
            turn_log_cap: turn_log_cap.as_deref(),
            profile_text: if dev { Some(SHIPPED_PROFILE) } else { None },
            xdg_data_home: xdg.as_deref(),
            home: home.as_deref(),
        })
    }

    /// Pure resolution. `profile_text` is the dev file. It is not read when
    /// `dev` is false, so a grant in that file cannot leak outside development.
    pub fn resolve(sources: HostSources<'_>) -> Result<Self, String> {
        let file = if sources.dev {
            parse_profile(sources.profile_text.unwrap_or(""))
        } else {
            HashMap::new()
        };
        let learn = consent(
            "GALION_HORBM_LEARN",
            sources.learn,
            file.get("GALION_HORBM_LEARN").map(String::as_str),
            sources.dev,
        );
        let remember = consent(
            "GALION_HORBM_REMEMBER",
            sources.remember,
            file.get("GALION_HORBM_REMEMBER").map(String::as_str),
            sources.dev,
        );
        let data_root = match nonempty(sources.data_root)
            .or_else(|| file.get("GALION_HORBM_DATA_ROOT").map(String::as_str))
        {
            Some(raw) => absolute("GALION_HORBM_DATA_ROOT", raw)?,
            None => platform_data_root(sources.xdg_data_home, sources.home)?,
        };
        let memory_dir = pick_path(
            "GALION_HORBM_MEMORY_DIR",
            sources.memory_dir,
            file.get("GALION_HORBM_MEMORY_DIR").map(String::as_str),
            data_root.join("memory"),
        )?;
        let learn_pack = pick_path(
            "GALION_HORBM_LEARN_PACK",
            sources.learn_pack,
            file.get("GALION_HORBM_LEARN_PACK").map(String::as_str),
            memory_dir.join("learn"),
        )?;
        let turn_log = pick_path(
            "GALION_HORBM_TURN_LOG",
            sources.turn_log,
            file.get("GALION_HORBM_TURN_LOG").map(String::as_str),
            data_root.join("logs").join("turns.jsonl"),
        )?;
        let cap_raw = nonempty(sources.turn_log_cap)
            .or_else(|| file.get("GALION_HORBM_TURN_LOG_CAP").map(String::as_str));
        let turn_log_cap = parse_cap(cap_raw)?;
        let mut learn_config = LearnConfig::from_flags(Some(learn.word.as_str()), None);
        learn_config.pack_dir = learn_pack.clone();
        let retrieval = RetrievalConfig::from_flags(Some(remember.word.as_str()), None);
        // `from_flags` is the grant. The stored word and the bool cannot drift.
        let learn = Consent {
            granted: learn_config.granted,
            ..learn
        };
        let remember = Consent {
            granted: retrieval.remember,
            ..remember
        };
        Ok(Self {
            dev: sources.dev,
            learn,
            remember,
            data_root,
            memory_dir: memory_dir.clone(),
            learn_pack,
            diary_path: memory_dir.join("person-memory.sqlite"),
            turn_log,
            turn_log_cap,
            turn_log_keep: DEFAULT_TURN_LOG_KEEP,
            retrieval,
            learn_config,
        })
    }

    /// Absolute deny config for tests and the scripted native session.
    /// Nothing is created. Grants stay off even if the process environment
    /// would have said grant.
    pub fn deny_under(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let memory_dir = root.join("memory");
        let learn_pack = memory_dir.join("learn");
        let off = Consent {
            granted: false,
            word: "deny".into(),
            source: "GALION_HORBM_LEARN unset (off)".into(),
        };
        let mut remember = off.clone();
        remember.source = "GALION_HORBM_REMEMBER unset (off)".into();
        let mut learn_config = LearnConfig::from_flags(Some("deny"), None);
        learn_config.pack_dir = learn_pack.clone();
        Self {
            dev: false,
            learn: off,
            remember,
            data_root: root.clone(),
            memory_dir: memory_dir.clone(),
            learn_pack,
            diary_path: memory_dir.join("person-memory.sqlite"),
            turn_log: root.join("logs").join("turns.jsonl"),
            turn_log_cap: DEFAULT_TURN_LOG_CAP,
            turn_log_keep: DEFAULT_TURN_LOG_KEEP,
            retrieval: RetrievalConfig::from_flags(Some("deny"), None),
            learn_config,
        }
    }

    /// Paths and grants. No secrets and no bind address.
    /// `retrieval_remember` is the typed [`RetrievalConfig`]. The card
    /// engine opens that thread from `remember.word`.
    pub fn startup_line(&self) -> String {
        format!(
            "horbm host: profile={} learn={} ({}) remember={} ({}) data_root={} memory_dir={} diary={} learn_pack={} turn_log={} turn_log_cap={} retrieval_remember={} (typed config)",
            if self.dev { "dev" } else { "off" },
            if self.learn.granted { "grant" } else { "deny" },
            self.learn.source,
            if self.remember.granted { "grant" } else { "deny" },
            self.remember.source,
            self.data_root.display(),
            self.memory_dir.display(),
            self.diary_path.display(),
            self.learn_pack.display(),
            self.turn_log.display(),
            self.turn_log_cap,
            self.retrieval.remember
        )
    }
}

/// The live process: one shared mind, one seal, one log.
pub struct HostSession {
    config: HostConfig,
    knowledge: PathBuf,
    mind: Arc<Mutex<HorbmMind>>,
    seal: Mutex<SessionSeal>,
    /// The miss `take_gap_for` returned on the previous turn. The next line
    /// teaches it or the window closes. Not a diary row.
    missed: Mutex<Option<String>>,
    /// Set once a line has taught a miss. `note` does not run again, so
    /// small talk cannot replace that clause.
    taught: AtomicBool,
    log: TurnLog,
    session_id: String,
    turns: AtomicU64,
    /// Rows handed to the brain. Count only. The text stays in the pack.
    learned_rows: AtomicUsize,
    /// True after a non-empty attach. An empty audit clears the thread only
    /// when this is set; the first empty audit leaves the spawn diary alone.
    pack_attached: AtomicBool,
    finished: AtomicBool,
    /// Set before shutdown seals. Mood and idle work skip the mind lock.
    stopping: AtomicBool,
}

impl HostSession {
    /// Create the memory directory only when remember or learn is granted.
    /// Opens the mind, the seal, and the log thread, then attaches the sealed
    /// pack when both grants are on. Does not listen.
    pub fn boot(config: HostConfig, knowledge: PathBuf) -> Result<Arc<Self>, String> {
        if config.remember.granted || config.learn.granted {
            fs::create_dir_all(&config.memory_dir)
                .map_err(|err| format!("create memory dir: {err}"))?;
        }
        if config.learn.granted {
            fs::create_dir_all(&config.learn_pack)
                .map_err(|err| format!("create learn pack: {err}"))?;
        }
        if let Some(parent) = config.turn_log.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent).map_err(|err| format!("create turn log dir: {err}"))?;
            }
        }
        let mind = Arc::new(Mutex::new(HorbmMind::open_configured(&knowledge, &config)));
        let seal = Mutex::new(SessionSeal::open(config.learn_config.clone()));
        let log = TurnLog::open(&config.turn_log, config.turn_log_cap, config.turn_log_keep)?;
        let session = Arc::new(Self {
            config,
            knowledge,
            mind,
            seal,
            missed: Mutex::new(None),
            taught: AtomicBool::new(false),
            log,
            session_id: new_session_id(),
            turns: AtomicU64::new(0),
            learned_rows: AtomicUsize::new(0),
            pack_attached: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            stopping: AtomicBool::new(false),
        });
        session.attach_pack();
        // The socket's first turn is held to 8s, and that turn is the shipped
        // kettle question. Open the diary and the retrieval path here, before
        // anything listens, and drop the reply. The seal and the turn log are
        // not touched.
        session.warm_reply_path();
        Ok(session)
    }

    fn warm_reply_path(&self) {
        let mut mind = self.mind.lock().unwrap_or_else(|err| err.into_inner());
        let _ = mind.turn("where is the kettle");
    }

    /// The one attach path. R11 S158 re-attaches after a retract through this same helper.
    ///
    /// Both grants and a live pack file: [`LearnPass::audit`] once, then
    /// [`HorbmMind::attach_learned`] with those rows. No grants, or no live
    /// file and nothing previously attached: return without constructing
    /// [`LearnPass`] and without calling `attach_learned`. `LearnPass::audit`
    /// on a missing file does not open SQLite, but constructing the pass is
    /// still boot work, and `set_learned([])` would replace the diary the
    /// card engine just opened. The spawn diary already has no learned rows,
    /// so an empty pack leaves it untouched. After a real attach, a missing
    /// or empty pack still forwards `[]` so a retract clears the thread.
    ///
    /// An audit or attach error is printed once and the count stays zero.
    /// The startup line prints the count, never the text. Not used on a turn.
    /// `finish` only seals.
    fn attach_pack(&self) -> usize {
        if self.finished.load(Ordering::SeqCst) {
            return self.learned_rows.load(Ordering::Relaxed);
        }
        let count = if self.config.learn.granted && self.config.remember.granted {
            self.attach_if_pack_exists()
        } else {
            0
        };
        self.learned_rows.store(count, Ordering::Relaxed);
        count
    }

    /// Stat the live file. Open the pack only when that file is present, or
    /// when a previous attach has to be cleared.
    fn attach_if_pack_exists(&self) -> usize {
        let live = self
            .config
            .learn_config
            .pack_dir
            .join(horbm::LEARN_PACK_LIVE)
            .join(horbm::LEARN_PACK_DB);
        if !live.is_file() && !self.pack_attached.load(Ordering::Relaxed) {
            return 0;
        }
        match LearnPass::open(self.config.learn_config.clone()).audit() {
            Ok(audit) => self.hand_learned(audit.rows),
            Err(err) => {
                eprintln!("horbm learn: {err}");
                0
            }
        }
    }

    /// Forward `rows` unless this is the first attach and the list is empty.
    fn hand_learned(&self, rows: Vec<horbm::LearnedRow>) -> usize {
        let count = rows.len();
        if count == 0 && !self.pack_attached.load(Ordering::Relaxed) {
            return 0;
        }
        let attached = {
            let mut mind = self.mind.lock().unwrap_or_else(|err| err.into_inner());
            mind.attach_learned(rows)
        };
        match attached {
            Ok(()) => {
                self.pack_attached.store(count > 0, Ordering::Relaxed);
                count
            }
            Err(err) => {
                eprintln!("horbm learn: {err}");
                0
            }
        }
    }

    pub fn config(&self) -> &HostConfig {
        &self.config
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn mind(&self) -> Arc<Mutex<HorbmMind>> {
        Arc::clone(&self.mind)
    }

    pub fn startup_line(&self) -> String {
        let mind = self.mind.lock().unwrap_or_else(|err| err.into_inner());
        format!(
            "{} persona={} knowledge_cards={} knowledge_dir={} learned_rows={}",
            self.config.startup_line(),
            mind.persona_id(),
            mind.knowledge_cards(),
            self.knowledge.display(),
            self.learned_rows.load(Ordering::Relaxed)
        )
    }

    /// One finished heard line. Notes the seal when learn is granted and
    /// appends `heard` and `reply` off the turn path.
    ///
    /// The note uses the miss kept from the previous turn. A line that
    /// teaches it stays in the slot, and later small talk does not replace
    /// it. With no teaching, the slot stays the last noted clause, as before.
    /// After `reply`, a gap this turn left and any research follow-up that
    /// has already finished are logged. Neither is spoken. A denied seal
    /// is not given the text.
    pub fn on_turn(&self, heard: &str, out: &TurnOut) {
        if self.finished.load(Ordering::SeqCst) {
            return;
        }
        let heard = heard.trim();
        if heard.is_empty() {
            return;
        }
        let turn_id = self.turns.fetch_add(1, Ordering::Relaxed).saturating_add(1);
        let at = timestamp_now();
        if self.config.learn.granted && !withhold(heard) {
            let person = self
                .mind
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .person_id();
            let source = ClauseSource {
                session: self.session_id.clone(),
                turn_id,
                time: at.clone(),
                consent_record: self.config.learn.source.clone(),
            };
            // Dropped before the log write. The miss is the previous turn's
            // gap; this line teaches it or falls through to today's note.
            let missed = self
                .missed
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .clone();
            let mut seal = self.seal.lock().unwrap_or_else(|err| err.into_inner());
            let kept = match missed.as_deref() {
                Some(prior) => seal.note_taught(prior, &person, heard, &source),
                None => false,
            };
            if kept {
                self.taught.store(true, Ordering::Relaxed);
            } else if !self.taught.load(Ordering::Relaxed) {
                seal.note(&person, heard, &source);
            }
        }
        self.log.record(event_line(
            &at,
            &self.session_id,
            &serde_json::json!({
                "kind": "heard",
                "turn": turn_id,
                "text": public_text(heard),
            }),
        ));
        self.log.record(event_line(
            &at,
            &self.session_id,
            &serde_json::json!({
                "kind": "reply",
                "turn": turn_id,
                "text": public_text(&out.reply),
                "source": out.answer_source(),
                "sources": out.sources,
            }),
        ));
        let (gap, follow) = {
            let mut mind = self.mind.lock().unwrap_or_else(|err| err.into_inner());
            let gap = mind.take_gap_for(heard);
            let follow = mind.research_follow_up();
            (gap, follow)
        };
        // One miss is the window. The next line teaches it, or this turn
        // replaces the window with its own gap, or closes it.
        {
            let mut missed = self.missed.lock().unwrap_or_else(|err| err.into_inner());
            *missed = if gap.is_some() {
                Some(heard.to_string())
            } else {
                None
            };
        }
        if let Some(gap) = gap {
            self.log.record(event_line(
                &at,
                &self.session_id,
                &gap_fields(turn_id, &gap),
            ));
        }
        if let Some(follow) = follow {
            self.log.record(event_line(
                &at,
                &self.session_id,
                &follow_up_fields(turn_id, &follow),
            ));
        }
    }

    /// One prefix-index lookup on an ASR partial. The guess is a draft query
    /// only and is never spoken. `draft_card` is a knowledge-card id or none.
    pub fn on_prefix_draft(
        &self,
        partial: &str,
        guess: &str,
        p_end: f64,
        eot_hint: bool,
        draft_card: Option<&str>,
    ) {
        if self.finished.load(Ordering::SeqCst) {
            return;
        }
        let at = timestamp_now();
        let upcoming = self.turns.load(Ordering::Relaxed).saturating_add(1);
        let p_end = if p_end.is_finite() { p_end } else { 0.0 };
        self.log.record(event_line(
            &at,
            &self.session_id,
            &serde_json::json!({
                "kind": "prefix",
                "turn": upcoming,
                "partial": public_text(partial),
                "guess": public_text(guess),
                "p_end": (p_end * 1000.0).round() / 1000.0,
                "eot_hint": eot_hint,
                "draft_card": draft_card,
            }),
        ));
    }

    pub fn on_inner(&self, verb: &str, lean: &str, surprise: f32, learned: bool, slots: &[String]) {
        if self.finished.load(Ordering::SeqCst) {
            return;
        }
        let at = timestamp_now();
        self.log.record(event_line(
            &at,
            &self.session_id,
            &serde_json::json!({
                "kind": "inner",
                "verb": verb,
                "lean": lean,
                "surprise": surprise,
                "learned": learned,
                "slots": slots,
            }),
        ));
    }

    pub fn on_mood(&self, arousal: f32, valence: f32, dominance: f32) {
        if self.finished.load(Ordering::SeqCst) {
            return;
        }
        let at = timestamp_now();
        self.log.record(event_line(
            &at,
            &self.session_id,
            &serde_json::json!({
                "kind": "mood",
                "arousal": arousal,
                "valence": valence,
                "dominance": dominance,
            }),
        ));
    }

    /// Diary `end_session`, then [`SessionSeal::seal`]. Both are no-ops when
    /// that consent is denied. Not called from [`Drop`]. A crash writes nothing.
    ///
    /// This does not audit the pack and does not call `attach_pack`.
    /// The seal is one write of the clause already held in RAM. The signal
    /// handler only wakes the runtime; this runs after that, on the blocking
    /// pool.
    /// Mood ticks and idle thoughts must not take the mind lock after this.
    pub fn begin_shutdown(&self) {
        self.stopping.store(true, Ordering::SeqCst);
    }

    pub fn is_stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }

    pub fn finish(&self) {
        self.begin_shutdown();
        if self.finished.swap(true, Ordering::SeqCst) {
            return;
        }
        let at = timestamp_now();
        {
            let mut mind = self.mind.lock().unwrap_or_else(|err| err.into_inner());
            let _ = mind.end_diary_session(&at);
        }
        match self
            .seal
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .seal()
        {
            Ok(_) => {}
            Err(err) if err.is_denied() => {}
            Err(err) => eprintln!("horbm learn: {err}"),
        }
        self.log.record_blocking(event_line(
            &at,
            &self.session_id,
            &serde_json::json!({ "kind": "session_end" }),
        ));
        self.log.close();
    }
}

fn event_line(at: &str, session: &str, fields: &serde_json::Value) -> String {
    let mut line = serde_json::json!({
        "ts": at,
        "session": session,
    });
    if let (Some(obj), Some(extra)) = (line.as_object_mut(), fields.as_object()) {
        for (key, value) in extra {
            obj.insert(key.clone(), value.clone());
        }
    }
    line.to_string()
}

fn public_text(text: &str) -> String {
    if withhold(text) || has_ipv4(text) {
        "withheld".into()
    } else {
        text.to_string()
    }
}

fn gap_fields(turn: u64, gap: &horbm::Gap) -> serde_json::Value {
    serde_json::json!({
        "kind": "gap",
        "turn": turn,
        "heard": public_text(&gap.heard),
        "reason": gap_reason(gap.reason),
        "advice": gap.advice,
    })
}

/// Log token for a gap. The match is exhaustive so a `Debug` string cannot land.
fn gap_reason(reason: horbm::GapReason) -> &'static str {
    match reason {
        horbm::GapReason::NoCard => "no_card",
        horbm::GapReason::CardUnspeakable => "card_unspeakable",
        horbm::GapReason::ResearchOff => "research_off",
        horbm::GapReason::ResearchMiss => "research_miss",
        horbm::GapReason::ResearchTimeout => "research_timeout",
        horbm::GapReason::ResearchUnreachable => "research_unreachable",
        horbm::GapReason::ResearchAnswered => "research_answered",
    }
}

fn follow_up_fields(turn: u64, follow: &horbm::ResearchFollowUp) -> serde_json::Value {
    let spoken = follow.spoken.as_deref().unwrap_or("");
    serde_json::json!({
        "kind": "follow_up",
        "turn": turn,
        "outcome": outcome_class(&follow.outcome),
        "sources": follow.sources,
        "text": public_text(spoken),
    })
}

/// Outcome class only. The answer body stays out of this field.
fn outcome_class(outcome: &horbm::AskOutcome) -> &'static str {
    match outcome {
        horbm::AskOutcome::Answer { .. } => "answer",
        horbm::AskOutcome::Miss => "miss",
        horbm::AskOutcome::Timeout => "timeout",
        horbm::AskOutcome::Unreachable => "unreachable",
    }
}

fn withhold(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "password",
        "passphrase",
        "api key",
        "api_key",
        "apikey",
        "secret key",
        "access token",
        "private key",
        "credential",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

fn has_ipv4(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() {
            if let Some(end) = ipv4_at(bytes, i) {
                let before_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
                let after_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
                if before_ok && after_ok {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

fn ipv4_at(bytes: &[u8], start: usize) -> Option<usize> {
    let mut i = start;
    for part in 0..4 {
        if part > 0 {
            if i >= bytes.len() || bytes[i] != b'.' {
                return None;
            }
            i += 1;
        }
        let begin = i;
        let mut value = 0u32;
        let mut digits = 0u32;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            digits += 1;
            if digits > 3 {
                return None;
            }
            value = value * 10 + u32::from(bytes[i] - b'0');
            if value > 255 {
                return None;
            }
            i += 1;
        }
        if digits == 0 || i == begin {
            return None;
        }
    }
    Some(i)
}

/// Bounded JSONL writer. `record` never waits. A full channel drops and counts.
pub struct TurnLog {
    tx: SyncSender<LogMsg>,
    dropped: Arc<AtomicU64>,
    join: Mutex<Option<JoinHandle<()>>>,
}

enum LogMsg {
    Line(String),
    Stop,
}

impl TurnLog {
    pub fn open(path: &Path, cap: u64, keep: usize) -> Result<Self, String> {
        if !path.is_absolute() {
            return Err(format!(
                "GALION_HORBM_TURN_LOG must be an absolute path (refusing {})",
                path.display()
            ));
        }
        let path = path.to_path_buf();
        let file = open_append(&path).map_err(|err| format!("open turn log: {err}"))?;
        let (tx, rx) = sync_channel(LOG_BOUND);
        let dropped = Arc::new(AtomicU64::new(0));
        let join = std::thread::Builder::new()
            .name("horbm-turn-log".into())
            .spawn(move || writer_loop(rx, path, cap, keep.max(1), file))
            .map_err(|err| format!("spawn turn log: {err}"))?;
        Ok(Self {
            tx,
            dropped,
            join: Mutex::new(Some(join)),
        })
    }

    pub fn record(&self, line: String) {
        offer(&self.tx, &self.dropped, LogMsg::Line(line));
    }

    /// Shutdown path. May wait for a free slot. A turn does not call this.
    pub fn record_blocking(&self, line: String) {
        let _ = self.tx.send(LogMsg::Line(line));
    }

    pub fn dropped(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    pub fn close(&self) {
        let _ = self.tx.send(LogMsg::Stop);
        if let Some(join) = self
            .join
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .take()
        {
            let _ = join.join();
        }
    }
}

impl Drop for TurnLog {
    fn drop(&mut self) {
        self.close();
    }
}

fn offer(tx: &SyncSender<LogMsg>, dropped: &AtomicU64, msg: LogMsg) -> bool {
    match tx.try_send(msg) {
        Ok(()) => true,
        Err(TrySendError::Full(_)) | Err(TrySendError::Disconnected(_)) => {
            dropped.fetch_add(1, Ordering::Relaxed);
            false
        }
    }
}

fn writer_loop(rx: Receiver<LogMsg>, path: PathBuf, cap: u64, keep: usize, file: File) {
    let mut slot = Some(file);
    while let Ok(msg) = rx.recv() {
        match msg {
            LogMsg::Stop => break,
            LogMsg::Line(line) => {
                if let Err(err) = write_line(&mut slot, &path, cap, keep, &line) {
                    eprintln!("horbm turn log: {err}");
                }
            }
        }
    }
}

fn write_line(
    slot: &mut Option<File>,
    path: &Path,
    cap: u64,
    keep: usize,
    line: &str,
) -> io::Result<()> {
    let len = slot
        .as_ref()
        .ok_or_else(|| io::Error::other("turn log closed"))?
        .metadata()?
        .len();
    if cap > 0 && len >= cap {
        if let Some(file) = slot.as_mut() {
            file.flush()?;
        }
        // Close before the rename so the live name is free on every platform.
        *slot = None;
        rotate(path, keep)?;
        *slot = Some(open_append(path)?);
    }
    let file = slot
        .as_mut()
        .ok_or_else(|| io::Error::other("turn log closed"))?;
    file.write_all(line.as_bytes())?;
    file.write_all(b"\n")?;
    file.flush()?;
    Ok(())
}

fn open_append(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

fn rotate(path: &Path, keep: usize) -> io::Result<()> {
    let _ = fs::remove_file(rotated(path, keep));
    for n in (1..keep).rev() {
        let from = rotated(path, n);
        if from.exists() {
            let _ = fs::rename(&from, rotated(path, n + 1));
        }
    }
    if path.exists() {
        fs::rename(path, rotated(path, 1))?;
    }
    Ok(())
}

fn rotated(path: &Path, n: usize) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{n}"));
    path.with_file_name(name)
}

fn consent(name: &str, operator: Option<&str>, file: Option<&str>, dev: bool) -> Consent {
    if let Some(word) = nonempty(operator) {
        return Consent {
            granted: word == "grant",
            word: word.to_string(),
            source: format!("{name}={word} (operator)"),
        };
    }
    if let Some(word) = nonempty(file) {
        return Consent {
            granted: word == "grant",
            word: word.to_string(),
            source: format!("{name}={word} (dev profile)"),
        };
    }
    if dev {
        return Consent {
            granted: true,
            word: "grant".into(),
            source: format!("{name}=grant (dev profile)"),
        };
    }
    Consent {
        granted: false,
        word: "deny".into(),
        source: format!("{name} unset (off)"),
    }
}

fn pick_path(
    label: &str,
    operator: Option<&str>,
    file: Option<&str>,
    fallback: PathBuf,
) -> Result<PathBuf, String> {
    if let Some(raw) = nonempty(operator) {
        return absolute(label, raw);
    }
    if let Some(raw) = nonempty(file) {
        return absolute(label, raw);
    }
    if !fallback.is_absolute() {
        return Err(format!(
            "{label} default is not absolute ({})",
            fallback.display()
        ));
    }
    Ok(fallback)
}

fn absolute(label: &str, raw: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(raw);
    if !path.is_absolute() {
        return Err(format!("{label} must be an absolute path (refusing {raw})"));
    }
    Ok(path)
}

fn parse_cap(raw: Option<&str>) -> Result<u64, String> {
    let Some(text) = raw else {
        return Ok(DEFAULT_TURN_LOG_CAP);
    };
    let n: u64 = text
        .parse()
        .map_err(|_| format!("GALION_HORBM_TURN_LOG_CAP must be a byte count, got {text}"))?;
    if n == 0 {
        return Err("GALION_HORBM_TURN_LOG_CAP must be greater than zero".into());
    }
    Ok(n)
}

fn parse_profile(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty() {
            continue;
        }
        let value = value.trim().trim_matches('"').trim().to_string();
        if value.is_empty() {
            continue;
        }
        out.insert(key.to_string(), value);
    }
    out
}

fn nonempty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|text| !text.is_empty())
}

fn platform_data_root(xdg: Option<&str>, home: Option<&str>) -> Result<PathBuf, String> {
    if let Some(xdg) = nonempty(xdg) {
        return absolute(
            "XDG_DATA_HOME",
            &PathBuf::from(xdg).join("galion/horbm").to_string_lossy(),
        );
    }
    #[cfg(target_os = "linux")]
    {
        let home = nonempty(home).ok_or_else(|| {
            "HOME is unset; set GALION_HORBM_DATA_ROOT to an absolute directory".to_string()
        })?;
        absolute(
            "HOME",
            &PathBuf::from(home)
                .join(".local/share/galion/horbm")
                .to_string_lossy(),
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = home;
        Err("set GALION_HORBM_DATA_ROOT to an absolute directory".into())
    }
}

fn new_session_id() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut left = RandomState::new().build_hasher();
    let mut right = RandomState::new().build_hasher();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    left.write_u64(nanos as u64);
    left.write_u64((nanos >> 64) as u64);
    right.write_u64(left.finish());
    format!("{:016x}{:016x}", left.finish(), right.finish())
}

fn timestamp_now() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{}.{:03}Z", format_unix(dur.as_secs()), dur.subsec_millis())
}

fn format_unix(secs: u64) -> String {
    let days = secs / 86_400;
    let tod = secs % 86_400;
    let hour = tod / 3_600;
    let minute = (tod % 3_600) / 60;
    let second = tod % 60;
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}")
}

/// Test hook: a full channel drops and does not block.
#[cfg(test)]
pub(crate) fn offer_drops_when_full() -> u64 {
    let (tx, _rx) = sync_channel(1);
    let dropped = AtomicU64::new(0);
    assert!(offer(&tx, &dropped, LogMsg::Line("one".into())));
    assert!(!offer(&tx, &dropped, LogMsg::Line("two".into())));
    dropped.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reply::ReplyEngine;

    #[test]
    fn unix_epoch_formats_as_utc() {
        assert_eq!(format_unix(0), "1970-01-01T00:00:00");
    }

    #[test]
    fn a_full_log_channel_drops() {
        assert_eq!(offer_drops_when_full(), 1);
    }

    #[test]
    fn withheld_text_is_not_the_secret() {
        assert_eq!(public_text("my password is hunter2"), "withheld");
        assert_eq!(public_text("where is the kettle"), "where is the kettle");
        let octets = [10_u8, 1, 2, 3];
        let dotted = format!("{}.{}.{}.{}", octets[0], octets[1], octets[2], octets[3]);
        assert!(has_ipv4(&format!("see {dotted} now")));
        assert!(!has_ipv4("the kettle is on the stove"));
    }

    #[test]
    fn a_miss_logs_one_gap_line_with_a_reason() {
        let (root, host) = deny_host("miss");
        let heard = "who won the match";
        let out = turn(&host, heard);
        host.on_turn(heard, &out);
        host.on_turn(heard, &out);
        let lines = finish_lines(&host, &root);
        let gaps: Vec<_> = lines.iter().filter(|line| line["kind"] == "gap").collect();
        assert_eq!(gaps.len(), 1, "{lines:?}");
        assert_eq!(gaps[0]["turn"].as_u64(), Some(1));
        assert_eq!(gaps[0]["heard"], heard);
        assert_eq!(gaps[0]["reason"], "no_card");
        assert_eq!(gaps[0]["advice"], horbm::GAP_ADVICE);
        assert_eq!(
            lines.iter().filter(|line| line["kind"] == "reply").count(),
            2
        );
        assert!(lines
            .iter()
            .any(|line| line["kind"] == "reply" && line["source"] == "miss"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_hit_logs_no_gap() {
        let (root, host) = deny_host("hit");
        let heard = "where is the kettle";
        let out = turn(&host, heard);
        assert_eq!(out.reply, "The kettle is on the stove.");
        host.on_turn(heard, &out);
        let lines = finish_lines(&host, &root);
        assert!(lines.iter().all(|line| line["kind"] != "gap"), "{lines:?}");
        assert_eq!(
            lines.iter().find(|line| line["kind"] == "reply").unwrap()["text"],
            "The kettle is on the stove."
        );
        assert_eq!(
            lines.iter().find(|line| line["kind"] == "reply").unwrap()["source"],
            "card"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_withheld_line_stays_withheld_in_the_gap() {
        let (root, host) = deny_host("secret");
        let heard = "what is the password";
        let out = turn(&host, heard);
        host.on_turn(heard, &out);
        host.finish();
        let raw = std::fs::read_to_string(root.join("logs").join("turns.jsonl")).unwrap();
        assert!(!raw.to_ascii_lowercase().contains("password"), "{raw}");
        let lines = parse_lines(&raw);
        let gap = lines.iter().find(|line| line["kind"] == "gap").unwrap();
        assert_eq!(gap["heard"], "withheld");
        assert_eq!(gap["reason"], "no_card");
        assert!(!gap.to_string().contains("password"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_granted_miss_logs_no_gap() {
        let (root, host) = grant_host("grant-miss");
        let kettle = turn(&host, "where is the kettle");
        assert_eq!(kettle.reply, "The kettle is on the stove.");
        host.on_turn("where is the kettle", &kettle);
        let miss = turn(&host, "who won the match");
        assert_eq!(miss.reply, "I don't know.");
        host.on_turn("who won the match", &miss);
        let lines = finish_lines(&host, &root);
        assert!(lines.iter().all(|line| line["kind"] != "gap"), "{lines:?}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_follow_up_is_logged_and_not_returned_as_a_reply() {
        // `HorbmMind` opens a `CardEngine`. That engine has no `ResearchAsk`
        // hook, so the live mind cannot carry this fake port. The line below
        // is the one `on_turn` writes. The spoken reply stays the local miss.
        let question = "why is the spare fuse missing from the drawer?";
        let research_line = "The spare fuse is in the drawer.";
        let calls = Arc::new(std::sync::atomic::AtomicU32::new(0));
        let mut brain = horbm::Brain::with_cards(
            NoCards,
            Some(Box::new(Once {
                calls: Arc::clone(&calls),
                answer: horbm::AskOutcome::Answer {
                    text: research_line.into(),
                    source: "notes".into(),
                },
            })),
        );
        let out = brain.turn(question);
        assert_eq!(out.reply, "I don't know.");
        assert!(!out.reply.contains("spare"));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        drop(out);
        let follow = wait_follow(&mut brain);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(follow.spoken.as_deref(), Some(research_line));
        let root = std::env::temp_dir().join(format!(
            "galion-gap-follow-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("turns.jsonl");
        let log = TurnLog::open(&path, 4096, 1).unwrap();
        log.record_blocking(event_line("t", "s", &follow_up_fields(2, &follow)));
        log.close();
        let raw = std::fs::read_to_string(&path).unwrap();
        let line: serde_json::Value = serde_json::from_str(raw.lines().next().unwrap()).unwrap();
        assert_eq!(line["kind"], "follow_up");
        assert_eq!(line["outcome"], "answer");
        assert_eq!(line["sources"], serde_json::json!(["research:notes"]));
        assert_eq!(line["text"], research_line);
        assert_ne!(line["kind"], "reply");
        assert_ne!(line["text"].as_str(), Some("I don't know."));
        let _ = std::fs::remove_dir_all(&root);

        let (host_root, host) = deny_host("follow-live");
        let live = turn(&host, question);
        assert_eq!(live.reply, "I don't know.");
        assert!(host
            .mind()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .research_follow_up()
            .is_none());
        host.on_turn(question, &live);
        let lines = finish_lines(&host, &host_root);
        assert!(lines.iter().all(|item| item["kind"] != "follow_up"));
        let gap = lines.iter().find(|item| item["kind"] == "gap").unwrap();
        assert_eq!(gap["reason"], "research_off");
        assert_eq!(gap["heard"], question);
        assert!(lines
            .iter()
            .filter(|item| item["kind"] == "reply")
            .all(|item| { item["text"] == "I don't know." }));
        let _ = std::fs::remove_dir_all(&host_root);
    }

    #[test]
    fn miss_then_teaching_line_seals_the_teaching_line() {
        let (root, host) = learn_host("taught", false);
        let miss = "who won the match";
        let teaching = "Northwind won the match";
        for line in [miss, teaching, "thanks"] {
            let out = turn(&host, line);
            host.on_turn(line, &out);
        }
        let rows = sealed_rows(&host, &root);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].text, teaching);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn question_after_miss_is_not_taught() {
        // The question covers the miss tokens. It is still a question, so
        // `note_taught` leaves the slot and the next line replaces it.
        let (root, host) = learn_host("question", false);
        let question = "Northwind won the match?";
        for line in ["who won the match", question, "thanks"] {
            let out = turn(&host, line);
            host.on_turn(line, &out);
        }
        let rows = sealed_rows(&host, &root);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].text, "thanks");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn no_miss_keeps_last_line() {
        // Remember is granted, so a retrieval miss never enters `Brain::gaps`.
        // The window stays shut and each heard line replaces the slot.
        let (root, host) = learn_host("last-line", true);
        let last = "thanks";
        for line in ["where is the kettle", "my name is Northwind", last] {
            let out = turn(&host, line);
            host.on_turn(line, &out);
        }
        let rows = sealed_rows(&host, &root);
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert_eq!(rows[0].text, last);
        assert!(
            rows[0].source.contains(";turn=3;"),
            "the last note replaces the earlier ones: {}",
            rows[0].source
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn denied_learn_notes_nothing() {
        let (root, host) = deny_host("denied-learn");
        for line in ["who won the match", "Northwind won the match", "thanks"] {
            let out = turn(&host, line);
            host.on_turn(line, &out);
        }
        host.finish();
        assert!(
            !root.join("memory").exists(),
            "denied learn created {}",
            root.join("memory").display()
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    fn deny_host(label: &str) -> (PathBuf, Arc<HostSession>) {
        let root = gap_root(label);
        let host = HostSession::boot(
            HostConfig::deny_under(&root),
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("knowledge"),
        )
        .unwrap();
        (root, host)
    }

    fn grant_host(label: &str) -> (PathBuf, Arc<HostSession>) {
        let root = gap_root(label);
        let mut cfg = HostConfig::deny_under(&root);
        cfg.remember.word = "grant".into();
        cfg.remember.granted = true;
        cfg.retrieval.remember = true;
        let host = HostSession::boot(
            cfg,
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("knowledge"),
        )
        .unwrap();
        (root, host)
    }

    /// Learn writes. `remember` stays off unless asked, so a card miss enters
    /// `Brain::gaps` and opens the teaching window.
    fn learn_host(label: &str, remember: bool) -> (PathBuf, Arc<HostSession>) {
        let root = gap_root(label);
        let mut cfg = HostConfig::deny_under(&root);
        cfg.learn.word = "grant".into();
        cfg.learn.granted = true;
        cfg.learn.source = "GALION_HORBM_LEARN=grant (operator)".into();
        cfg.learn_config.granted = true;
        if remember {
            cfg.remember.word = "grant".into();
            cfg.remember.granted = true;
            cfg.retrieval.remember = true;
        }
        let host = HostSession::boot(
            cfg,
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("knowledge"),
        )
        .unwrap();
        (root, host)
    }

    fn sealed_rows(host: &HostSession, root: &Path) -> Vec<horbm::LearnedRow> {
        host.finish();
        let pack = root.join("memory").join("learn");
        horbm::LearnPass::open(horbm::LearnConfig::granted(&pack))
            .audit()
            .expect("learn audit")
            .rows
    }

    fn gap_root(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "galion-gap-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ))
    }

    fn turn(host: &HostSession, heard: &str) -> TurnOut {
        host.mind()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .turn(heard)
            .unwrap()
    }

    fn finish_lines(host: &HostSession, root: &Path) -> Vec<serde_json::Value> {
        host.finish();
        let raw = std::fs::read_to_string(root.join("logs").join("turns.jsonl")).unwrap();
        parse_lines(&raw)
    }

    fn parse_lines(raw: &str) -> Vec<serde_json::Value> {
        raw.lines()
            .filter(|line| !line.is_empty())
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn wait_follow(brain: &mut horbm::Brain) -> horbm::ResearchFollowUp {
        let started = std::time::Instant::now();
        loop {
            if let Some(follow) = brain.research_follow_up() {
                return follow;
            }
            if started.elapsed() > std::time::Duration::from_secs(2) {
                panic!("research follow-up did not arrive");
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    struct NoCards;

    impl horbm::CardLookup for NoCards {
        fn lookup(&self, _query: &str) -> Option<horbm::CardHit> {
            None
        }
    }

    struct Once {
        calls: Arc<std::sync::atomic::AtomicU32>,
        answer: horbm::AskOutcome,
    }

    impl horbm::ResearchAsk for Once {
        fn ask(&mut self, _question: &str, _cap: std::time::Duration) -> horbm::AskOutcome {
            self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.answer.clone()
        }
    }
}
