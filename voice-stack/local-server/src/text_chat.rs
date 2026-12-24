// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Text-only HORBM chat. No mic, no Vosk, no Piper, no mouth.
//!
//! Bind is loopback. Port 7881 is refused. Knowledge cards, the optional
//! prefix index, and the optional local reply pack are read from env paths.
//! A factual miss is exactly `I don't know.` Dialogue text is never used as
//! a fact.

use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use tokio::signal;

use crate::bind::require_loopback;
use crate::brain::{knowledge_dir, HorbmMind};

const LIVE_PORT: u16 = 7881;
const DEFAULT_PORT: u16 = 7884;
const HISTORY: usize = 8;
const UNKNOWN: &str = "I don't know.";
const SMALLTALK_FALLBACK: &str = "I'm here. What do you want to talk about?";

/// CLI and env for `--text-only`.
pub struct TextChatConfig {
    pub addr: SocketAddr,
    pub ui_dir: PathBuf,
}

#[derive(Clone)]
struct ChatState {
    engine: Arc<Mutex<ChatEngine>>,
    ui_dir: PathBuf,
    prefix_on: bool,
    replies_on: bool,
    cards: usize,
}

struct ChatEngine {
    mind: HorbmMind,
    replies: Option<horbm_prefix::PrefixReplies>,
    sessions: HashMap<String, Session>,
}

#[derive(Default)]
struct Session {
    turns: VecDeque<Turn>,
    recent_bot: VecDeque<String>,
    topic: Vec<String>,
    last_card_id: Option<String>,
    last_card_lines: Vec<String>,
    last_card_spoken: usize,
    turn: u64,
}

#[derive(Clone)]
struct Turn {
    user: String,
    bot: String,
}

#[derive(Deserialize)]
struct ChatIn {
    text: String,
    session_id: Option<String>,
}

#[derive(Deserialize)]
struct ResetIn {
    session_id: Option<String>,
}

#[derive(Serialize)]
struct ChatOut {
    reply: String,
    source: &'static str,
    card_id: Option<String>,
    latency_ms: u64,
    turn: u64,
    session_id: String,
}

struct Answer {
    reply: String,
    source: &'static str,
    card_id: Option<String>,
}

/// Start the text-chat server. Does not open Vosk, Piper, Matcha, or Silero.
pub async fn serve_text_chat(cfg: TextChatConfig) -> Result<(), String> {
    if cfg.addr.port() == LIVE_PORT {
        return Err("text-only chat refuses port 7881".into());
    }
    require_loopback(cfg.addr).map_err(|err| err.to_string())?;

    let knowledge = knowledge_dir();
    let mind = HorbmMind::open(&knowledge);
    let cards = mind.knowledge_cards();
    eprintln!(
        "text-chat: knowledge {} ({} cards)",
        mind.knowledge_path().display(),
        cards
    );

    let prefix = crate::duplex_mode::load_prefix();
    let replies = load_chat_replies();
    let replies_on = replies.is_some();
    eprintln!(
        "text-chat: prefix={} convo={}",
        prefix.gate.state,
        if replies_on { "on" } else { "off" }
    );

    let engine = ChatEngine {
        mind,
        replies,
        sessions: HashMap::new(),
    };
    let state = ChatState {
        engine: Arc::new(Mutex::new(engine)),
        ui_dir: cfg.ui_dir,
        prefix_on: prefix.value.is_some(),
        replies_on,
        cards,
    };

    let app = Router::new()
        .route("/chat", get(chat_page))
        .route("/chat/", get(chat_page))
        .route("/health", get(health))
        .route("/api/chat", post(api_chat))
        .route("/api/chat/reset", post(api_reset))
        .with_state(state);

    let listener = TcpListener::bind(cfg.addr)
        .await
        .map_err(|err| format!("bind {}: {err}", cfg.addr))?;
    let bound = listener
        .local_addr()
        .map_err(|err| format!("local addr: {err}"))?;
    require_loopback(bound).map_err(|err| err.to_string())?;
    eprintln!("text-chat: listening on http://{bound}/chat (loopback only)");

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|err| err.to_string())
}

pub fn default_text_addr() -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], DEFAULT_PORT))
}

fn load_chat_replies() -> Option<horbm_prefix::PrefixReplies> {
    let gate = crate::optional::find_replies_chat();
    let Some(path) = gate.path.clone() else {
        eprintln!("convo-replies: off ({})", gate.reason);
        return None;
    };
    match horbm_prefix::PrefixReplies::load(&path) {
        Ok(table) => {
            eprintln!(
                "convo-replies: loaded {} ({} utterances)",
                path.display(),
                table.len()
            );
            Some(table)
        }
        Err(err) => {
            eprintln!("convo-replies: off ({err})");
            None
        }
    }
}

async fn chat_page(State(state): State<ChatState>) -> Response {
    let path = state.ui_dir.join("chat.html");
    match std::fs::read_to_string(&path) {
        Ok(html) => Html(html).into_response(),
        Err(_) => (StatusCode::NOT_FOUND, "chat.html missing").into_response(),
    }
}

async fn health(State(state): State<ChatState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "ok": true,
        "mode": "text-only",
        "cards": state.cards,
        "prefix_index": if state.prefix_on { "on" } else { "off" },
        "convo_replies": if state.replies_on { "on" } else { "off" },
    }))
}

async fn api_chat(State(state): State<ChatState>, Json(body): Json<ChatIn>) -> Response {
    let started = Instant::now();
    let text = body.text.trim().to_string();
    if text.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "text is empty"})),
        )
            .into_response();
    }
    let session_id = body
        .session_id
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| "default".into());
    let mut engine = state.engine.lock().unwrap_or_else(|err| err.into_inner());
    let out = engine.turn(&session_id, &text, started);
    Json(out).into_response()
}

async fn api_reset(State(state): State<ChatState>, Json(body): Json<ResetIn>) -> Json<serde_json::Value> {
    let session_id = body
        .session_id
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| "default".into());
    let mut engine = state.engine.lock().unwrap_or_else(|err| err.into_inner());
    engine.sessions.remove(&session_id);
    Json(serde_json::json!({"ok": true, "session_id": session_id}))
}

async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c().await.ok();
    };
    #[cfg(unix)]
    let terminate = async {
        match signal::unix::signal(signal::unix::SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
}

impl ChatEngine {
    fn turn(&mut self, session_id: &str, text: &str, started: Instant) -> ChatOut {
        let answer = self.route(session_id, text);
        let session = self.sessions.entry(session_id.to_string()).or_default();
        session.turn = session.turn.saturating_add(1);
        session.turns.push_back(Turn {
            user: text.to_string(),
            bot: answer.reply.clone(),
        });
        while session.turns.len() > HISTORY {
            session.turns.pop_front();
        }
        session.recent_bot.push_back(answer.reply.clone());
        while session.recent_bot.len() > HISTORY {
            session.recent_bot.pop_front();
        }
        ChatOut {
            reply: answer.reply,
            source: answer.source,
            card_id: answer.card_id,
            latency_ms: started.elapsed().as_millis() as u64,
            turn: session.turn,
            session_id: session_id.to_string(),
        }
    }

    fn route(&mut self, session_id: &str, text: &str) -> Answer {
        let norm = horbm_prefix::normalize(text);
        let follow = follow_up_kind(&norm);
        let query = self.expand_follow_up(session_id, text, &norm, follow);

        if follow.is_none() {
            if let Some(answer) = self.smalltalk(session_id, &norm) {
                self.remember_topic(session_id, &norm, None, &[]);
                return answer;
            }
        }

        let factual = is_factual(&query) || matches!(follow, Some(FollowUp::Why | FollowUp::More));
        if factual || follow.is_some() {
            if let Some(answer) = self.card_answer(session_id, &query, follow) {
                return answer;
            }
            if factual && follow.is_none() {
                return Answer {
                    reply: UNKNOWN.into(),
                    source: "miss",
                    card_id: None,
                };
            }
            if matches!(follow, Some(FollowUp::Why | FollowUp::More)) {
                if let Some(answer) = self.next_card_sentence(session_id) {
                    return answer;
                }
                if is_factual_follow_topic(self.sessions.get(session_id)) {
                    return Answer {
                        reply: UNKNOWN.into(),
                        source: "miss",
                        card_id: None,
                    };
                }
            }
        }

        if let Some(answer) = self.convo_answer(session_id, &query) {
            return answer;
        }
        if follow.is_some() {
            if let Some(last) = self.last_user(session_id) {
                if let Some(answer) = self.convo_answer(session_id, &last) {
                    return answer;
                }
            }
        }

        if let Some((_key, reply)) = self.mind.chat_phrase(&query) {
            if !self.repeated(session_id, &reply) {
                self.remember_topic(session_id, &norm, None, &[]);
                return Answer {
                    reply,
                    source: "phrase",
                    card_id: None,
                };
            }
        }

        if factual {
            Answer {
                reply: UNKNOWN.into(),
                source: "miss",
                card_id: None,
            }
        } else {
            Answer {
                reply: SMALLTALK_FALLBACK.into(),
                source: "miss",
                card_id: None,
            }
        }
    }

    fn smalltalk(&self, session_id: &str, norm: &str) -> Option<Answer> {
        let (reply, source) = smalltalk_line(norm)?;
        let reply = self.pick_fresh(session_id, &[reply.to_string()])?;
        Some(Answer {
            reply,
            source,
            card_id: None,
        })
    }

    fn card_answer(&mut self, session_id: &str, query: &str, follow: Option<FollowUp>) -> Option<Answer> {
        let lookup = if matches!(follow, Some(FollowUp::About)) {
            query.to_string()
        } else if follow.is_some() {
            self.topic_query(session_id, query)
        } else {
            query.to_string()
        };
        let (id, line) = self.mind.chat_card(&lookup)?;
        let sentences = split_sentences(&line);
        let spoken = sentences.first().cloned().unwrap_or(line.clone());
        if self.repeated(session_id, &spoken) {
            if let Some(next) = sentences.get(1) {
                self.remember_card(session_id, &id, &sentences, 1);
                self.remember_topic(session_id, &horbm_prefix::normalize(&lookup), Some(&id), &[]);
                return Some(Answer {
                    reply: next.clone(),
                    source: "card",
                    card_id: Some(id),
                });
            }
        }
        self.remember_card(session_id, &id, &sentences, 0);
        self.remember_topic(session_id, &horbm_prefix::normalize(&lookup), Some(&id), &[]);
        Some(Answer {
            reply: spoken,
            source: "card",
            card_id: Some(id),
        })
    }

    fn next_card_sentence(&mut self, session_id: &str) -> Option<Answer> {
        let session = self.sessions.get(session_id)?;
        let id = session.last_card_id.clone()?;
        let next_idx = session.last_card_spoken.saturating_add(1);
        let line = session.last_card_lines.get(next_idx)?.clone();
        let lines = session.last_card_lines.clone();
        self.remember_card(session_id, &id, &lines, next_idx);
        Some(Answer {
            reply: line,
            source: "card",
            card_id: Some(id),
        })
    }

    fn convo_answer(&mut self, session_id: &str, query: &str) -> Option<Answer> {
        let table = self.replies.as_ref()?;
        let hits = table.chat_candidates(query);
        if hits.is_empty() {
            return None;
        }
        let texts: Vec<String> = hits.into_iter().map(|hit| hit.text).collect();
        let reply = self.pick_fresh(session_id, &texts)?;
        self.remember_topic(session_id, &horbm_prefix::normalize(query), None, &[]);
        Some(Answer {
            reply,
            source: "convo",
            card_id: None,
        })
    }

    fn expand_follow_up(
        &self,
        session_id: &str,
        text: &str,
        norm: &str,
        follow: Option<FollowUp>,
    ) -> String {
        match follow {
            Some(FollowUp::About) => {
                let rest = about_topic(norm);
                if rest.is_empty() {
                    text.to_string()
                } else {
                    rest
                }
            }
            Some(_) => self.topic_query(session_id, text),
            None => text.to_string(),
        }
    }

    fn topic_query(&self, session_id: &str, fallback: &str) -> String {
        let Some(session) = self.sessions.get(session_id) else {
            return fallback.to_string();
        };
        if session.topic.is_empty() {
            if let Some(turn) = session.turns.back() {
                return turn.user.clone();
            }
            return fallback.to_string();
        }
        session.topic.join(" ")
    }

    fn remember_topic(
        &mut self,
        session_id: &str,
        norm: &str,
        card_id: Option<&str>,
        extra: &[String],
    ) {
        let session = self.sessions.entry(session_id.to_string()).or_default();
        let mut topic = content_keywords(norm);
        topic.extend(extra.iter().cloned());
        if !topic.is_empty() {
            session.topic = topic;
        }
        if let Some(id) = card_id {
            session.last_card_id = Some(id.to_string());
        }
    }

    fn remember_card(&mut self, session_id: &str, id: &str, lines: &[String], spoken: usize) {
        let session = self.sessions.entry(session_id.to_string()).or_default();
        session.last_card_id = Some(id.to_string());
        session.last_card_lines = lines.to_vec();
        session.last_card_spoken = spoken;
    }

    fn last_user(&self, session_id: &str) -> Option<String> {
        self.sessions
            .get(session_id)
            .and_then(|session| session.turns.back().map(|turn| turn.user.clone()))
    }

    fn repeated(&self, session_id: &str, reply: &str) -> bool {
        self.sessions
            .get(session_id)
            .and_then(|session| session.turns.back().map(|turn| turn.bot.as_str() == reply))
            .unwrap_or(false)
    }

    fn pick_fresh(&self, session_id: &str, candidates: &[String]) -> Option<String> {
        let last = self.sessions.get(session_id).and_then(|session| {
            session
                .turns
                .back()
                .map(|turn| turn.bot.clone())
                .or_else(|| session.recent_bot.back().cloned())
        });
        for line in candidates {
            if last.as_ref() != Some(line) {
                return Some(line.clone());
            }
        }
        candidates.first().cloned()
    }
}

#[derive(Clone, Copy)]
enum FollowUp {
    Why,
    More,
    About,
}

fn follow_up_kind(norm: &str) -> Option<FollowUp> {
    match norm {
        "why" | "why is that" | "why s that" | "and why" => Some(FollowUp::Why),
        "tell me more" | "what else" | "and then" | "go on" | "more" | "continue" => {
            Some(FollowUp::More)
        }
        other if other.starts_with("what about ")
            || other.starts_with("and what about ")
            || other.starts_with("how about ") =>
        {
            Some(FollowUp::About)
        }
        _ => None,
    }
}

fn about_topic(norm: &str) -> String {
    for prefix in ["and what about ", "what about ", "how about "] {
        if let Some(rest) = norm.strip_prefix(prefix) {
            return rest.to_string();
        }
    }
    String::new()
}

fn smalltalk_line(norm: &str) -> Option<(&'static str, &'static str)> {
    // Exact normalised keys. "who" and "how" stay distinct: stopwords are
    // not stripped, so "who are you" cannot land on "how are you".
    let reply = match norm {
        "hello" | "hi" | "hey" | "hi there" | "hey there" | "good morning" | "good afternoon"
        | "good evening" => "Hi. I'm here.",
        "who are you" | "who is this" | "who is galion" | "what is your name"
        | "what s your name" | "whats your name" => "I'm Galion.",
        "what are you" | "what can you do" | "what do you do" => {
            "I'm a voice program, still learning to talk."
        }
        "are you a human" | "are you human" | "are you a person" | "am i talking to a human"
        | "am i talking to a person" => {
            "I'm artificial mind by GalionLabs. Not human, a new kind of mind, first of many."
        }
        "how are you" | "how are you doing" | "how s it going" | "how re you" => "I'm here.",
        "thanks" | "thank you" | "thanks a lot" => "I'm here.",
        "goodbye" | "good bye" | "bye" | "bye bye" | "see you" | "see you later" | "good night" => {
            "Talk soon."
        }
        _ => return None,
    };
    Some((reply, "phrase"))
}

fn is_factual(text: &str) -> bool {
    let norm = horbm_prefix::normalize(text);
    if smalltalk_line(&norm).is_some() {
        return false;
    }
    const STARTS: &[&str] = &[
        "what is ",
        "what s ",
        "whats ",
        "what are ",
        "what was ",
        "what were ",
        "who is ",
        "who was ",
        "who were ",
        "who are ",
        "how does ",
        "how do ",
        "how did ",
        "how is ",
        "why does ",
        "why do ",
        "why is ",
        "why are ",
        "where is ",
        "where was ",
        "where are ",
        "when did ",
        "when was ",
        "when is ",
        "which ",
    ];
    STARTS.iter().any(|prefix| norm.starts_with(prefix)) || text.trim().ends_with('?')
}

fn is_factual_follow_topic(session: Option<&Session>) -> bool {
    let Some(session) = session else {
        return false;
    };
    if session.last_card_id.is_some() {
        return true;
    }
    session
        .turns
        .back()
        .map(|turn| is_factual(&turn.user))
        .unwrap_or(false)
}

fn content_keywords(norm: &str) -> Vec<String> {
    horbm_prefix::words(norm)
        .into_iter()
        .filter(|word| word.len() > 2 && !is_chat_stop(word))
        .map(str::to_string)
        .take(6)
        .collect()
}

fn is_chat_stop(word: &str) -> bool {
    matches!(
        word,
        "the" | "and" | "for" | "are" | "you" | "your" | "what" | "who" | "how" | "why"
            | "where" | "when" | "was" | "were" | "does" | "did" | "this" | "that" | "with"
            | "from" | "have" | "has" | "had" | "not" | "but" | "about" | "tell" | "more"
            | "please" | "just"
    )
}

fn split_sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        cur.push(ch);
        if matches!(ch, '.' | '!' | '?') {
            let piece = cur.trim().to_string();
            if !piece.is_empty() {
                out.push(piece);
            }
            cur.clear();
        }
    }
    let tail = cur.trim();
    if !tail.is_empty() {
        out.push(tail.to_string());
    }
    if out.is_empty() && !text.trim().is_empty() {
        out.push(text.trim().to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn engine() -> ChatEngine {
        let knowledge = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("knowledge");
        ChatEngine {
            mind: HorbmMind::open(&knowledge),
            replies: None,
            sessions: HashMap::new(),
        }
    }

    #[test]
    fn who_are_you_does_not_match_how_are_you() {
        let mut chat = engine();
        let who = chat.turn("s", "who are you", Instant::now());
        let how = chat.turn("s", "how are you", Instant::now());
        assert_eq!(who.reply, "I'm Galion.");
        assert_eq!(how.reply, "I'm here.");
        assert_ne!(who.reply, how.reply);
        assert_eq!(who.source, "phrase");
        assert_eq!(how.source, "phrase");
    }

    #[test]
    fn factual_miss_is_exact_unknown() {
        let mut chat = engine();
        let miss = chat.turn("s", "What is the population of Atlantis?", Instant::now());
        assert_eq!(miss.reply, "I don't know.");
        assert_eq!(miss.source, "miss");
    }

    #[test]
    fn kettle_card_answers_and_follow_up_stays_on_topic() {
        let mut chat = engine();
        let hit = chat.turn("s", "what is a kettle", Instant::now());
        assert_eq!(hit.source, "card");
        assert_eq!(hit.card_id.as_deref(), Some("kettle"));
        assert!(hit.reply.to_ascii_lowercase().contains("kettle"));
        let more = chat.turn("s", "tell me more", Instant::now());
        assert_ne!(more.reply, "Hi. I'm here.");
        assert!(
            more.reply.to_ascii_lowercase().contains("kettle")
                || more.reply.to_ascii_lowercase().contains("stove")
                || more.reply == "I don't know."
        );
    }

    #[test]
    fn greeting_is_phrase() {
        let mut chat = engine();
        let hello = chat.turn("s", "hello", Instant::now());
        assert_eq!(hello.reply, "Hi. I'm here.");
        assert_eq!(hello.source, "phrase");
    }
}
