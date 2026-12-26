// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Conversation fallback: chat, questions, recall, negation, remote URLs.

use horbm_agent::{parse, Agent, AgentTurn, Route, ToolCall, ToolError, ToolExecutor, ToolOutput};

struct Rec {
    n: usize,
}

impl ToolExecutor for Rec {
    fn execute(&mut self, _call: &ToolCall) -> Result<ToolOutput, ToolError> {
        self.n += 1;
        Ok(ToolOutput {
            summary: "ran".to_string(),
        })
    }
}

fn conversation(heard: &str) {
    assert_eq!(parse(heard), Route::Conversation, "{heard:?}");
}

#[test]
fn chat_and_questions_are_conversation() {
    conversation("hello");
    conversation("how are you");
    conversation("what is the population of Atlantis?");
    conversation("tell me a story");
    conversation("");
    conversation("   ");
}

#[test]
fn horbm_recall_stays_conversation() {
    conversation("do you remember the kettle");
    conversation("what did I tell you about the bowl");
    conversation("what do you remember");
}

#[test]
fn negated_commands_are_conversation() {
    conversation("don't set a timer for 5 minutes");
    conversation("do not forget the kettle");
    conversation("never open http://127.0.0.1:7881/");
}

#[test]
fn remote_url_is_not_open_local() {
    conversation("open https://example.com");
    conversation("open http://example.com/page");
    conversation("open the door");
}

#[test]
fn incomplete_commands_are_conversation() {
    conversation("set a timer");
    conversation("find the file");
    conversation("remember");
    conversation("forget");
    conversation("forget that");
    conversation("switch mode to");
}

#[test]
fn agent_conversation_does_not_call_executor() {
    let mut agent = Agent::new();
    let mut rec = Rec { n: 0 };
    let turn = agent.turn("what is the population of Atlantis?", &mut rec);
    assert_eq!(turn, AgentTurn::Conversation);
    assert_eq!(rec.n, 0);
}

#[test]
fn new_command_replaces_pending_confirm() {
    let mut agent = Agent::new();
    let mut rec = Rec { n: 0 };
    assert!(matches!(
        agent.turn("forget that the kettle is blue", &mut rec),
        AgentTurn::Confirm(_)
    ));
    let turn = agent.turn("check system health", &mut rec);
    assert!(matches!(turn, AgentTurn::Executed { .. }));
    assert_eq!(rec.n, 1);
    assert!(agent.pending().is_none());
}
