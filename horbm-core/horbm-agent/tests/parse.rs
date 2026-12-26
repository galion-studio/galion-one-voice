// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Intent parsing: each core task, and the risk that kind carries.

use horbm_agent::{parse, RiskLevel, Route, ToolKind};

fn action(heard: &str) -> (ToolKind, RiskLevel, u64, String) {
    match parse(heard) {
        Route::Action(call) => (call.kind, call.risk, call.args.seconds, call.args.text),
        Route::Conversation => panic!("expected action for {heard:?}"),
    }
}

#[test]
fn set_timer_minutes() {
    let (kind, risk, seconds, text) = action("set a timer for 5 minutes");
    assert_eq!(kind, ToolKind::SetTimer);
    assert_eq!(risk, RiskLevel::Reversible);
    assert_eq!(seconds, 300);
    assert!(text.is_empty());
}

#[test]
fn set_timer_seconds_and_hours() {
    assert_eq!(action("timer 30 seconds").2, 30);
    assert_eq!(action("Set Timer For 2 Hours").2, 7200);
    assert_eq!(action("please set a timer 10").2, 600);
}

#[test]
fn check_system_health() {
    let (kind, risk, _, _) = action("check system health");
    assert_eq!(kind, ToolKind::CheckSystemHealth);
    assert_eq!(risk, RiskLevel::ReadOnly);
    assert_eq!(action("how's the system?").0, ToolKind::CheckSystemHealth);
    assert_eq!(action("system status").0, ToolKind::CheckSystemHealth);
}

#[test]
fn find_local_file() {
    let (kind, risk, _, text) = action("find the file notes.txt");
    assert_eq!(kind, ToolKind::FindLocalFile);
    assert_eq!(risk, RiskLevel::ReadOnly);
    assert_eq!(text, "notes.txt");
    assert_eq!(action("where is the file kettle.md").3, "kettle.md");
}

#[test]
fn open_local_url_loopback_and_path() {
    let (kind, risk, _, text) = action("open http://127.0.0.1:7881/");
    assert_eq!(kind, ToolKind::OpenLocalUrl);
    assert_eq!(risk, RiskLevel::NeedsConfirm);
    assert_eq!(text, "http://127.0.0.1:7881/");

    assert_eq!(
        action("open url http://localhost:7881/").3,
        "http://localhost:7881/"
    );
    assert_eq!(action(r"open G:\galion\notes.txt").3, r"g:\galion\notes.txt");
    assert_eq!(action("open /tmp/galion.txt").3, "/tmp/galion.txt");
    assert_eq!(
        action("open file:///G:/galion/readme.md").3,
        "file:///g:/galion/readme.md"
    );
}

#[test]
fn remember_and_forget_fact() {
    let (kind, risk, _, text) = action("remember that the kettle is blue");
    assert_eq!(kind, ToolKind::RememberFact);
    assert_eq!(risk, RiskLevel::Reversible);
    assert_eq!(text, "the kettle is blue");

    let (kind, risk, _, text) = action("forget that the kettle is blue");
    assert_eq!(kind, ToolKind::ForgetFact);
    assert_eq!(risk, RiskLevel::NeedsConfirm);
    assert_eq!(text, "the kettle is blue");
}

#[test]
fn switch_mode() {
    let (kind, risk, _, text) = action("switch mode to quiet");
    assert_eq!(kind, ToolKind::SwitchMode);
    assert_eq!(risk, RiskLevel::Reversible);
    assert_eq!(text, "quiet");
    assert_eq!(action("switch to research mode").3, "research");
}

#[test]
fn risk_is_fixed_per_kind() {
    assert_eq!(ToolKind::CheckSystemHealth.risk(), RiskLevel::ReadOnly);
    assert_eq!(ToolKind::FindLocalFile.risk(), RiskLevel::ReadOnly);
    assert_eq!(ToolKind::SetTimer.risk(), RiskLevel::Reversible);
    assert_eq!(ToolKind::RememberFact.risk(), RiskLevel::Reversible);
    assert_eq!(ToolKind::SwitchMode.risk(), RiskLevel::Reversible);
    assert_eq!(ToolKind::OpenLocalUrl.risk(), RiskLevel::NeedsConfirm);
    assert_eq!(ToolKind::ForgetFact.risk(), RiskLevel::NeedsConfirm);
}
