// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs

//! `samantha-local` — loopback UI server. See README.md.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use samantha_local_server::{
    duplex_factory, knowledge_dir, live_factory_with, load_prefix_opt, load_replies_opt,
    serve_until_ctrl_c, session_ttl_from_env, HostConfig, HostSession, OptionalReport, RefState,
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
    let mut mouth = std::env::var("GALION_DUPLEX_MOUTH").unwrap_or_else(|_| "piper".into());
    let mut addr_set = false;
    let mut port: Option<u16> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!(
                    "samantha-local [--port 7881] [--addr 127.0.0.1:7881] [--ui DIR]\n\
                     [--mouth piper|matcha|stub] [--half-duplex] [--profile dev]\n\
                     Default is the duplex mic loop on 127.0.0.1:7881. --half-duplex\n\
                     is the previous half-duplex path. --port sets 127.0.0.1:PORT.\n\
                     Binds 127.0.0.1 or ::1. GALION_VOICE_WS overrides the default when --addr is absent.\n\
                     GALION_SAMANTHA_WS is a deprecated alias and logs one warning.\n\
                     Duplex reads GALION_HORBM_KNOWLEDGE, GALION_VOSK_MODEL, and HORBM_DATA.\n\
                     GALION_VOSK_MODEL selects the recognizer. Unset, a present lgraph model\n\
                     is used, then the small model. Missing stays off.\n\
                     GALION_EOT_SILENCE_MS is the sentence pause (default 640, clamped to 480-720).\n\
                     GALION_PREFIX_INDEX and GALION_CONVO_REPLIES select those files.\n\
                     Unset, a present prefix.fst or replies.fst is used. Missing stays off.\n\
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
    let addr: SocketAddr = addr_s
        .parse()
        .map_err(|_| format!("address must be 127.0.0.1:PORT or [::1]:PORT, got {addr_s}"))?;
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
    let replies = load_replies_opt();
    if let Some(table) = replies.value.clone() {
        host.mind()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .set_replies(Some(table));
    }
    let (vosk_model, vosk_why) = match galion_sam_asr::resolve_vosk_model() {
        Ok(model) => (model.kind, model.why),
        Err(err) => {
            let msg = err.to_string();
            if msg.starts_with("GALION_VOSK_MODEL=") {
                ("off", msg)
            } else {
                (
                    "off",
                    "no Vosk model on disk (sh horbm-poc/scripts/fetch-all-optional.sh)".into(),
                )
            }
        }
    };
    let cfg = host.config();
    let optional = OptionalReport {
        prefix_index: "off",
        prefix_why: String::new(),
        convo_replies: replies.on,
        convo_replies_count: replies
            .value
            .as_ref()
            .map(|table| table.len() as u64)
            .unwrap_or(0),
        convo_why: replies.why,
        vosk_model,
        vosk_why,
        remember: if cfg.remember.granted { "on" } else { "off" },
        remember_why: cfg.remember.source.clone(),
        learn: if cfg.learn.granted { "on" } else { "off" },
        learn_why: cfg.learn.source.clone(),
    };
    let duplex = !half_duplex;
    let factory = if duplex {
        let kind = horbm_duplex_poc::parse_mouth(&mouth)?;
        if kind == horbm_duplex_poc::MouthKind::Chimera {
            return Err("duplex mouth is piper or matcha".into());
        }
        let prefix = load_prefix_opt();
        let optional = OptionalReport {
            prefix_index: prefix.on,
            prefix_why: prefix.why,
            ..optional
        };
        eprintln!(
            "duplex: on mouth={} prefix={} convo={} vosk={}",
            kind.name(),
            optional.prefix_index,
            optional.convo_replies,
            optional.vosk_model
        );
        let factory = duplex_factory(Arc::clone(&host), kind, prefix.value);
        (factory, optional)
    } else {
        let optional = OptionalReport {
            prefix_index: "off",
            prefix_why: "half-duplex does not read the prefix index".into(),
            ..optional
        };
        eprintln!(
            "duplex: off (half-duplex) convo={} vosk={}",
            optional.convo_replies, optional.vosk_model
        );
        (live_factory_with(Arc::clone(&host)), optional)
    };
    let (factory, optional) = factory;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    runtime
        .block_on(serve_until_ctrl_c(
            addr,
            ui_dir,
            factory,
            RefState::from_env(),
            require_session,
            session_ttl_from_env(),
            host,
            duplex,
            optional,
        ))
        .map_err(|e| e.to_string())
}
