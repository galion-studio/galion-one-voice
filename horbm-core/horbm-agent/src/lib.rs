// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Galion Labs
//! Deterministic one-brain router.
//!
//! [`parse`] turns one plain-English utterance into [`Route::Conversation`]
//! or [`Route::Action`]. Conversation is the hand-off to HORBM chat and
//! knowledge. An action is one core companion task.
//!
//! [`Agent::turn`] is the gated path. [`RiskLevel::ReadOnly`] and
//! [`RiskLevel::Reversible`] call [`ToolExecutor::execute`].
//! [`RiskLevel::NeedsConfirm`] returns a [`ConfirmPrompt`] and does not
//! execute until a later turn presents the matching token.
//!
//! No model, no network, no `unsafe`. The executor is the only way out.

#![forbid(unsafe_code)]

mod confirm;
mod parse;

pub use confirm::{token_for, ConfirmPrompt};
pub use parse::parse;

/// What this utterance is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Route {
    /// Hand off to HORBM chat and knowledge.
    Conversation,
    /// One core companion task.
    Action(ToolCall),
}

/// How much a tool call is allowed to do before a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RiskLevel {
    /// Reads local state. Runs without a token.
    ReadOnly,
    /// Changes local state that can be undone. Runs without a token.
    Reversible,
    /// Destructive or external. Returns a prompt. Does not execute.
    NeedsConfirm,
}

impl RiskLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ReadOnly => "read_only",
            Self::Reversible => "reversible",
            Self::NeedsConfirm => "needs_confirm",
        }
    }
}

/// The seven companion tasks this router knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ToolKind {
    SetTimer,
    CheckSystemHealth,
    FindLocalFile,
    OpenLocalUrl,
    RememberFact,
    ForgetFact,
    SwitchMode,
}

impl ToolKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SetTimer => "SetTimer",
            Self::CheckSystemHealth => "CheckSystemHealth",
            Self::FindLocalFile => "FindLocalFile",
            Self::OpenLocalUrl => "OpenLocalUrl",
            Self::RememberFact => "RememberFact",
            Self::ForgetFact => "ForgetFact",
            Self::SwitchMode => "SwitchMode",
        }
    }

    /// Risk is a property of the kind, not of the wording.
    pub const fn risk(self) -> RiskLevel {
        match self {
            Self::CheckSystemHealth | Self::FindLocalFile => RiskLevel::ReadOnly,
            Self::SetTimer | Self::RememberFact | Self::SwitchMode => RiskLevel::Reversible,
            Self::OpenLocalUrl | Self::ForgetFact => RiskLevel::NeedsConfirm,
        }
    }
}

/// Arguments for one [`ToolKind`]. Unused fields stay empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolArgs {
    /// Timer length in seconds. Zero when the call is not a timer.
    pub seconds: u64,
    /// File query, fact text, mode name, or local URL. Empty when unused.
    pub text: String,
}

impl ToolArgs {
    pub fn none() -> Self {
        Self {
            seconds: 0,
            text: String::new(),
        }
    }

    pub fn seconds(seconds: u64) -> Self {
        Self {
            seconds,
            text: String::new(),
        }
    }

    pub fn text(text: impl Into<String>) -> Self {
        Self {
            seconds: 0,
            text: text.into(),
        }
    }
}

/// One parsed companion task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCall {
    pub kind: ToolKind,
    pub risk: RiskLevel,
    pub args: ToolArgs,
}

impl ToolCall {
    pub fn new(kind: ToolKind, args: ToolArgs) -> Self {
        Self {
            kind,
            risk: kind.risk(),
            args,
        }
    }
}

/// What the executor reports after a call that was allowed to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolOutput {
    pub summary: String,
}

/// Why an allowed call did not finish.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolError {
    pub message: String,
}

impl ToolError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// Local plugins implement this. The router never talks to the OS itself.
pub trait ToolExecutor {
    fn execute(&mut self, call: &ToolCall) -> Result<ToolOutput, ToolError>;
}

/// One gated turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentTurn {
    /// Not a core command. The host hands the line to HORBM.
    Conversation,
    /// `NeedsConfirm` and no matching token yet. Nothing ran.
    Confirm(ConfirmPrompt),
    /// The executor ran.
    Executed { call: ToolCall, output: ToolOutput },
    /// The executor ran and returned an error.
    Failed { call: ToolCall, error: ToolError },
    /// A pending prompt was dropped. Nothing ran.
    Cancelled,
    /// A confirm line whose token did not match. Nothing ran. The prompt stays.
    TokenRejected { prompt: ConfirmPrompt },
}

/// Holds at most one pending confirmation.
#[derive(Clone, Debug, Default)]
pub struct Agent {
    pending: Option<ConfirmPrompt>,
}

impl Agent {
    pub fn new() -> Self {
        Self { pending: None }
    }

    /// The prompt waiting for a token, if any.
    pub fn pending(&self) -> Option<&ConfirmPrompt> {
        self.pending.as_ref()
    }

    /// Parse `heard`, gate on risk, and call `executor` only when allowed.
    pub fn turn(&mut self, heard: &str, executor: &mut impl ToolExecutor) -> AgentTurn {
        if let Some(pending) = self.pending.clone() {
            match confirm::read_reply(heard) {
                confirm::Reply::Cancel => {
                    self.pending = None;
                    return AgentTurn::Cancelled;
                }
                confirm::Reply::Token(token) => {
                    if token.eq_ignore_ascii_case(&pending.token) {
                        self.pending = None;
                        return run(pending.call, executor);
                    }
                    return AgentTurn::TokenRejected { prompt: pending };
                }
                confirm::Reply::Other => {
                    if confirm::is_bare_affirmation(heard) {
                        // "yes" without the token is not confirmation.
                        return AgentTurn::TokenRejected { prompt: pending };
                    }
                    // A new line drops the unused prompt. The new line is routed.
                    self.pending = None;
                }
            }
        }

        match parse(heard) {
            Route::Conversation => AgentTurn::Conversation,
            Route::Action(call) if call.risk == RiskLevel::NeedsConfirm => {
                let prompt = ConfirmPrompt::for_call(call);
                self.pending = Some(prompt.clone());
                AgentTurn::Confirm(prompt)
            }
            Route::Action(call) => run(call, executor),
        }
    }
}

fn run(call: ToolCall, executor: &mut impl ToolExecutor) -> AgentTurn {
    match executor.execute(&call) {
        Ok(output) => AgentTurn::Executed { call, output },
        Err(error) => AgentTurn::Failed { call, error },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rec {
        calls: Vec<ToolCall>,
    }

    impl ToolExecutor for Rec {
        fn execute(&mut self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
            self.calls.push(call.clone());
            Ok(ToolOutput {
                summary: call.kind.as_str().to_string(),
            })
        }
    }

    #[test]
    fn readonly_runs_without_a_token() {
        let mut agent = Agent::new();
        let mut rec = Rec { calls: Vec::new() };
        let turn = agent.turn("check system health", &mut rec);
        match turn {
            AgentTurn::Executed { call, .. } => {
                assert_eq!(call.kind, ToolKind::CheckSystemHealth);
                assert_eq!(call.risk, RiskLevel::ReadOnly);
            }
            other => panic!("expected execute, got {other:?}"),
        }
        assert_eq!(rec.calls.len(), 1);
        assert!(agent.pending().is_none());
    }
}
