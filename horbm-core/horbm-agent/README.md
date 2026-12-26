# horbm-agent

Perpetual Open MIT License. © 2026 Galion Labs.

Deterministic one-brain router for the Galion companion. A plain-English
utterance becomes either conversation (hand off to HORBM chat and knowledge)
or one core tool call. There is no LLM on this path, no network, and no
paid API. CPU only. Local first.

This crate is standalone. It is not a member of the root workspace, of
`horbm/Cargo.toml`, or of `voice-stack/Cargo.toml`. Real plugins live
behind [`ToolExecutor`]. This crate does not open files, bind sockets, or
touch the diary.

## Route

[`parse`] reads one utterance and returns [`Route`]:

| Route | When |
| --- | --- |
| [`Route::Conversation`] | The line is chat, a question, empty, negated, or not a core command. |
| [`Route::Action`] | The line is one of the seven companion tasks below. |

Core tasks:

| Tool | Risk | Example |
| --- | --- | --- |
| `SetTimer` | Reversible | `set a timer for 5 minutes` |
| `CheckSystemHealth` | ReadOnly | `check system health` |
| `FindLocalFile` | ReadOnly | `find the file notes.txt` |
| `OpenLocalUrl` | NeedsConfirm | `open http://127.0.0.1:7881/` |
| `RememberFact` | Reversible | `remember that the kettle is blue` |
| `ForgetFact` | NeedsConfirm | `forget that the kettle is blue` |
| `SwitchMode` | Reversible | `switch mode to quiet` |

`OpenLocalUrl` accepts only a local target: `file://`, loopback HTTP(S)
(`127.0.0.1`, `localhost`, `[::1]`), a Windows drive path, or a POSIX
absolute path. A remote URL stays conversation.

`do you remember` and `what did I tell you` stay conversation. Those lines
belong to HORBM recall, not to `RememberFact`.

## Risk and confirmation

Every [`ToolCall`] carries a [`RiskLevel`]:

- `ReadOnly` and `Reversible` run as soon as [`Agent::turn`] sees them.
- `NeedsConfirm` does not run. [`Agent::turn`] returns a
  [`ConfirmPrompt`] with a token. The executor is not called.

The next turn must be `confirm <token>` (or `yes <token>`). The token is
eight hex digits tied to that exact call. A wrong token or a bare `yes`
does not execute, and the prompt stays. `cancel` drops the prompt.
A new command drops the pending prompt and routes the new line.

Founder rule: every destructive or external action needs that explicit
token before execution. `ForgetFact` and `OpenLocalUrl` are those actions.

## Plug-in

```rust
use horbm_agent::{Agent, ToolCall, ToolError, ToolExecutor, ToolOutput};

struct LocalActions;

impl ToolExecutor for LocalActions {
    fn execute(&mut self, call: &ToolCall) -> Result<ToolOutput, ToolError> {
        // horbm-actions fills this in. This crate never calls the OS.
        Ok(ToolOutput {
            summary: call.kind.as_str().to_string(),
        })
    }
}

let mut agent = Agent::new();
let mut tools = LocalActions;
let _turn = agent.turn("check system health", &mut tools);
```

## Laptop tests

Do not treat an unrun test as a pass. On the laptop (`G:\galion`):

```bash
cargo test --manifest-path horbm-core/horbm-agent/Cargo.toml
cargo clippy --manifest-path horbm-core/horbm-agent/Cargo.toml --all-targets -- -D warnings
```

The tests cover intent parsing, confirmation gating, and conversation
fallback. They use a recording executor. They do not touch the disk or
the network.

## Licence

MIT. This crate uses only the Rust standard library.
