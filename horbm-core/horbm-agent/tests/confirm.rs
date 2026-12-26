// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Confirmation gating: NeedsConfirm never executes without the token.

use horbm_agent::{
    parse, token_for, Agent, AgentTurn, Route, ToolCall, ToolError, ToolExecutor, ToolKind,
    ToolOutput,
};

struct Rec {
    calls: Vec<ToolCall>,
}

impl Rec {
    fn new() -> Self {
        Self { calls: Vec::new() }
    }
}

impl ToolExecutor for Rec {
    fn execute(&mut self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        self.calls.push(call.clone());
        Ok(ToolOutput {
            summary: call.kind.as_str().to_string(),
        })
    }
}

fn forget_call() -> ToolCall {
    match parse("forget that the kettle is blue") {
        Route::Action(call) => call,
        Route::Conversation => panic!("forget should parse"),
    }
}

#[test]
fn needs_confirm_does_not_execute() {
    let mut agent = Agent::new();
    let mut rec = Rec::new();
    let turn = agent.turn("forget that the kettle is blue", &mut rec);
    match turn {
        AgentTurn::Confirm(prompt) => {
            assert_eq!(prompt.call.kind, ToolKind::ForgetFact);
            assert_eq!(prompt.token, token_for(&prompt.call));
            assert!(prompt.message.contains(&prompt.token));
            assert!(agent.pending().is_some());
        }
        other => panic!("expected confirm, got {other:?}"),
    }
    assert!(rec.calls.is_empty());
}

#[test]
fn matching_token_executes_once() {
    let mut agent = Agent::new();
    let mut rec = Rec::new();
    let prompt = match agent.turn("forget that the kettle is blue", &mut rec) {
        AgentTurn::Confirm(prompt) => prompt,
        other => panic!("expected confirm, got {other:?}"),
    };
    assert!(rec.calls.is_empty());

    let turn = agent.turn(&format!("confirm {}", prompt.token), &mut rec);
    match turn {
        AgentTurn::Executed { call, output } => {
            assert_eq!(call.kind, ToolKind::ForgetFact);
            assert_eq!(output.summary, "ForgetFact");
        }
        other => panic!("expected execute, got {other:?}"),
    }
    assert_eq!(rec.calls.len(), 1);
    assert!(agent.pending().is_none());
}

#[test]
fn yes_plus_token_also_executes() {
    let mut agent = Agent::new();
    let mut rec = Rec::new();
    let token = match agent.turn("open http://127.0.0.1:7881/", &mut rec) {
        AgentTurn::Confirm(prompt) => prompt.token,
        other => panic!("expected confirm, got {other:?}"),
    };
    let turn = agent.turn(&format!("yes {token}"), &mut rec);
    assert!(matches!(turn, AgentTurn::Executed { .. }));
    assert_eq!(rec.calls.len(), 1);
    assert_eq!(rec.calls[0].kind, ToolKind::OpenLocalUrl);
}

#[test]
fn wrong_token_does_not_execute() {
    let mut agent = Agent::new();
    let mut rec = Rec::new();
    let prompt = match agent.turn("forget that the kettle is blue", &mut rec) {
        AgentTurn::Confirm(prompt) => prompt,
        other => panic!("expected confirm, got {other:?}"),
    };
    let wrong = if prompt.token == "00000000" {
        "ffffffff"
    } else {
        "00000000"
    };
    let turn = agent.turn(&format!("confirm {wrong}"), &mut rec);
    assert!(matches!(turn, AgentTurn::TokenRejected { .. }));
    assert!(rec.calls.is_empty());
    assert!(agent.pending().is_some());
}

#[test]
fn bare_yes_does_not_execute() {
    let mut agent = Agent::new();
    let mut rec = Rec::new();
    let _ = agent.turn("forget that the kettle is blue", &mut rec);
    let turn = agent.turn("yes", &mut rec);
    assert!(matches!(turn, AgentTurn::TokenRejected { .. }));
    assert!(rec.calls.is_empty());
    assert!(agent.pending().is_some());
}

#[test]
fn cancel_drops_pending_without_execute() {
    let mut agent = Agent::new();
    let mut rec = Rec::new();
    let _ = agent.turn("open http://localhost/", &mut rec);
    let turn = agent.turn("cancel", &mut rec);
    assert_eq!(turn, AgentTurn::Cancelled);
    assert!(rec.calls.is_empty());
    assert!(agent.pending().is_none());
}

#[test]
fn reversible_and_readonly_skip_the_prompt() {
    let mut agent = Agent::new();
    let mut rec = Rec::new();
    assert!(matches!(
        agent.turn("set a timer for 1 minute", &mut rec),
        AgentTurn::Executed { .. }
    ));
    assert!(matches!(
        agent.turn("find file notes.txt", &mut rec),
        AgentTurn::Executed { .. }
    ));
    assert!(matches!(
        agent.turn("remember that the kettle is blue", &mut rec),
        AgentTurn::Executed { .. }
    ));
    assert!(matches!(
        agent.turn("switch mode to quiet", &mut rec),
        AgentTurn::Executed { .. }
    ));
    assert_eq!(rec.calls.len(), 4);
    assert!(agent.pending().is_none());
}

#[test]
fn token_changes_with_the_fact() {
    let a = forget_call();
    let b = match parse("forget that the kettle is red") {
        Route::Action(call) => call,
        Route::Conversation => panic!("forget should parse"),
    };
    assert_ne!(token_for(&a), token_for(&b));
}

#[test]
fn executor_error_is_failed_not_silent() {
    struct Boom;
    impl ToolExecutor for Boom {
        fn execute(&mut self, _call: &ToolCall) -> Result<ToolOutput, ToolError> {
            Err(ToolError::new("disk unreadable"))
        }
    }
    let mut agent = Agent::new();
    let mut boom = Boom;
    match agent.turn("check system health", &mut boom) {
        AgentTurn::Failed { error, .. } => assert_eq!(error.message, "disk unreadable"),
        other => panic!("expected fail, got {other:?}"),
    }
}
