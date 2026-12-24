// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs

//! `samantha-local` — loopback UI server. See README.md.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use samantha_local_server::{
    duplex_factory, knowledge_dir, live_factory_with, load_prefix, load_replies, optional,
    serve_until_ctrl_c, session_ttl_from_env, HostConfig, HostSession, RefState,
};

fn main() -> ExitCode {
    match real_main() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("samantha-local: {err}");
            ExitCode::from(1)
        }
    }
}

fn real_main() -> Result<(), String> {
    let mut addr_s =
        samantha_local_server::env_alias::read("GALION_VOICE_WS", "GALION_SAMANTHA_WS")
            .unwrap_or_else(|| "127.0.0.1:7881".into());
    let mut ui = samantha_local_server::env_alias::read("GALION_VOICE_UI", "GALION_SAMANTHA_UI")
        .unwrap_or_else(|| "ui".into());
    let mut cli_dev = false;
    let mut half_duplex = false;
    let mut text_only = false;
    let mut mouth = std::env::var("GALION_DUPLEX_MOUTH").unwrap_or_else(|_| "piper".into());
    let mut addr_set = false;
    let mut port: Option<u16> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!(
                    "samantha-local [--port 7881] [--addr 127.0.0.1:7881] [--ui DIR]\n\
                     [--mouth piper|matcha|stub] [--half-duplex] [--text-only] [--profile dev]\n\
                     Default is the duplex mic loop on 127.0.0.1:7881. --half-duplex\n\
                     is the previous half-duplex path. --text-only is HORBM typed chat\n\
                     on 127.0.0.1:7884. It refuses port 7881 and does not open Vosk,\n\
                     Piper, Matcha, Silero, or a microphone. --port sets 127.0.0.1:PORT.\n\
                     Binds 127.0.0.1 or ::1. GALION_VOICE_WS overrides the default when --addr is absent.\n\
                     GALION_SAMANTHA_WS is a deprecated alias and logs one warning.\n\
                     Duplex reads GALION_HORBM_KNOWLEDGE, GALION_VOSK_MODEL, and HORBM_DATA.\n\
                     GALION_VOSK_MODEL stays the small model unless you point it at another directory.\n\
                     An unset model is picked up from weights/asr or horbm-poc/data/asr when that directory is complete.\n\
                     GALION_EOT_SILENCE_MS is the finished-line pause (default 240, clamped to 160-720). Fillers stay at 640.\n\
                     GALION_PREFIX_INDEX is optional. Unset, a prefix.fst already on disk is loaded.\n\
                     GALION_CONVO_REPLIES is ignored. replies.fst and replies.pack are not loaded and are not spoken.\n\
                     A missing prefix file stays off. GET /health lists every optional part with on/off and why.\n\
                     The duplex mouth is Piper unless --mouth or GALION_DUPLEX_MOUTH says otherwise.\n\
                     This binary is built with rustc 1.100.1.\n\
                     GALION_HORBM_PROFILE=dev or --profile dev loads dev.env. Learn and remember\n\
                     then default to grant unless the operator set a value. Outside that profile\n\
                     both stay off unless the operator sets grant.\n\
                     GALION_VOICE_REF is reported as set, missing, or unset.\n\
                     GALION_SAMANTHA_REF is a deprecated alias and logs one warning.\n\
                     Half-duplex turns run through horbm-voice. brain=horbm and mouth_device=cpu unless cuda is explicit.\n\
                     The half-duplex CPU mouth is Piper LJ Speech only when this binary was built with --features piper.\n\
                     GALION_MOUTH=native speaks the turn text on this socket and returns no PCM.\n\
                     GALION_SAMANTHA_WEIGHTS and GALION_SAMANTHA_DEVICE are deprecated aliases."
                );
                return Ok(());
            }
            "--addr" => {
                addr_s = args
                    .next()
                    .ok_or_else(|| "--addr needs 127.0.0.1:PORT or [::1]:PORT".to_string())?;
                addr_set = true;
            }
            "--port" => {
                let raw = args
                    .next()
                    .ok_or_else(|| "--port needs a number".to_string())?;
                port = Some(
                    raw.parse::<u16>()
                        .map_err(|_| format!("--port needs a number, got {raw}"))?,
                );
            }
            "--ui" => {
                ui = args
                    .next()
                    .ok_or_else(|| "--ui needs a directory".to_string())?;
            }
            "--mouth" => {
                mouth = args
                    .next()
                    .ok_or_else(|| "--mouth needs piper, matcha, or stub".to_string())?;
            }
            "--half-duplex" => half_duplex = true,
            "--duplex" => half_duplex = false,
            "--text-only" => text_only = true,
            "--profile" => {
                let name = args
                    .next()
                    .ok_or_else(|| "--profile needs dev".to_string())?;
                if name != "dev" {
                    return Err(format!("unknown profile {name}"));
                }
                cli_dev = true;
            }
            other => return Err(format!("unknown argument {other} (try --help)")),
        }
    }
    if port.is_some() && addr_set {
        return Err("--port and --addr together are ambiguous".into());
    }
    if let Some(port) = port {
        addr_s = format!("127.0.0.1:{port}");
    }
    if text_only && !addr_set && port.is_none() {
        addr_s = samantha_local_server::default_text_addr().to_string();
    }
    let addr: SocketAddr = addr_s
        .parse()
        .map_err(|_| format!("address must be 127.0.0.1:PORT or [::1]:PORT, got {addr_s}"))?;
    if text_only {
        if addr.port() == 7881 {
            return Err("text-only chat refuses port 7881".into());
        }
        let ui_dir = PathBuf::from(&ui);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        return runtime.block_on(samantha_local_server::serve_text_chat(
            samantha_local_server::TextChatConfig { addr, ui_dir },
        ));
    }
    let ui_dir = PathBuf::from(&ui);
    if !ui_dir.join("index.html").is_file() {
        eprintln!(
            "samantha-local: no index.html in {} (health and the websocket still start)",
            ui_dir.display()
        );
    }
    let require_session = std::env::var("GALION_REQUIRE_SESSION").ok().as_deref() == Some("1");
    let config = HostConfig::resolve_process(cli_dev)?;
    let host = HostSession::boot(config, knowledge_dir())?;
    eprintln!("{}", host.startup_line());
    // The reply pack is not a mouth, even when the files are already on disk.
    let replies = load_replies();
    let convo_count = 0;
    let duplex = !half_duplex;
    let (factory, prefix_gate) = if duplex {
        let kind = horbm_duplex_poc::parse_mouth(&mouth)?;
        if kind == horbm_duplex_poc::MouthKind::Chimera {
            return Err("duplex mouth is piper or matcha".into());
        }
        let prefix = load_prefix();
        eprintln!(
            "duplex: on mouth={} prefix={} convo={}",
            kind.name(),
            prefix.gate.state,
            replies.gate.state
        );
        (
            duplex_factory(Arc::clone(&host), kind, prefix.value),
            prefix.gate,
        )
    } else {
        eprintln!("duplex: off (half-duplex) convo={}", replies.gate.state);
        let gate = optional::Gate {
            state: "off",
            reason: "half-duplex does not load the prefix index".into(),
            path: None,
        };
        (live_factory_with(Arc::clone(&host)), gate)
    };
    let cfg = host.config();
    let voice_ref = RefState::from_env();
    let parts = optional::report(&optional::Facts {
        duplex,
        mouth: &mouth,
        prefix: &prefix_gate,
        replies: &replies.gate,
        replies_count: convo_count,
        vosk: &optional::find_vosk(),
        vosk_lib: &optional::find_vosk_lib(),
        learn_on: cfg.learn.granted,
        learn_why: &cfg.learn.source,
        remember_on: cfg.remember.granted,
        remember_why: &cfg.remember.source,
        dev: cfg.dev,
        require_session,
        eot_ms: optional::sentence_pause_ms(),
        voice_ref: voice_ref.as_str(),
        native_mouth: optional::native_mouth_selected(),
    });
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime
        .block_on(serve_until_ctrl_c(
            addr,
            ui_dir,
            factory,
            voice_ref,
            require_session,
            session_ttl_from_env(),
            host,
            duplex,
            parts,
            convo_count,
        ))
        .map_err(|e| e.to_string())
}
