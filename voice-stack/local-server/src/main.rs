// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs

//! `samantha-local` — loopback UI server. See README.md.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use samantha_local_server::{
    duplex_factory, knowledge_dir, live_factory_with, load_prefix, load_replies,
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
    let mut mouth_request = std::env::var("GALION_DUPLEX_MOUTH")
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let mut addr_set = false;
    let mut port: Option<u16> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!(
                    "samantha-local [--port 7881] [--addr 127.0.0.1:7881] [--ui DIR]\n\
                     [--mouth auto|matcha|piper|stub] [--half-duplex] [--profile dev]\n\
                     Default is the duplex mic loop on 127.0.0.1:7881. --half-duplex\n\
                     is the previous half-duplex path. --port sets 127.0.0.1:PORT.\n\
                     Binds 127.0.0.1 or ::1. GALION_VOICE_WS overrides the default when --addr is absent.\n\
                     GALION_SAMANTHA_WS is a deprecated alias and logs one warning.\n\
                     Duplex reads GALION_HORBM_KNOWLEDGE, GALION_VOSK_MODEL, and HORBM_DATA.\n\
                     GALION_VOSK_MODEL stays the small model unless you point it at another directory.\n\
                     GALION_EOT_SILENCE_MS is the sentence pause (default 640, clamped to 480-720).\n\
                     GALION_PREFIX_INDEX is optional. A missing index stays off.\n\
                     GALION_CONVO_REPLIES is optional. Unset, replies stay off.\n\
                     The duplex mouth is Matcha when those files are under HORBM_DATA.\n\
                     Missing Matcha files use Piper when its files are there, else the tone.\n\
                     --mouth and GALION_DUPLEX_MOUTH override that. auto is the same pick.\n\
                     chimera is refused. GET /health matcha is on or off, with matcha_why.\n\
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
                mouth_request = Some(
                    args.next()
                        .ok_or_else(|| "--mouth needs auto, matcha, piper, or stub".to_string())?,
                );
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
    let replies = load_replies();
    let convo_on = replies.is_some();
    let convo_count = replies
        .as_ref()
        .map(|table| table.len() as u64)
        .unwrap_or(0);
    if replies.is_some() {
        host.mind()
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .set_replies(replies);
    }
    let duplex = !half_duplex;
    let mut prefix_on = false;
    let (factory, matcha, matcha_why) = if duplex {
        let picked = horbm_duplex_poc::resolve_mouth(mouth_request.as_deref())?;
        let prefix = load_prefix();
        prefix_on = prefix.is_some();
        eprintln!(
            "duplex: on mouth={} matcha={} ({}) prefix={} convo={}",
            picked.kind.name(),
            picked.matcha,
            picked.why,
            if prefix_on { "on" } else { "off" },
            if convo_on { "on" } else { "off" }
        );
        (
            duplex_factory(Arc::clone(&host), picked.kind, prefix),
            picked.matcha,
            picked.why,
        )
    } else {
        eprintln!(
            "duplex: off (half-duplex) convo={}",
            if convo_on { "on" } else { "off" }
        );
        (live_factory_with(Arc::clone(&host)), "off", "half-duplex")
    };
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
            prefix_on,
            if convo_on { "on" } else { "off" },
            convo_count,
            matcha,
            matcha_why,
        ))
        .map_err(|e| e.to_string())
}
