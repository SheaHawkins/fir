//! Agent Client Protocol (ACP) client.
//!
//! All ACP communication lives in this module. It spawns a coding harness as a child
//! process, speaks ACP v1 to it over stdio, and reports what the agent does as plain
//! [`Event`]s, so the rest of fir never touches protocol types.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::v1::ConnectionTo;
use agent_client_protocol::v1::schema::{
    ContentBlock, InitializeRequest, NewSessionRequest, PermissionOption, PermissionOptionKind,
    PromptRequest, RequestPermissionOutcome, RequestPermissionRequest, RequestPermissionResponse,
    SelectedPermissionOutcome, SessionNotification, SessionUpdate, StopReason, TextContent,
    ToolKind,
};
use agent_client_protocol::{AcpAgent, AcpAgentConfig, Agent, Client};
use anyhow::bail;

/// A coding harness fir can drive over ACP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum Harness {
    /// Claude Code, through the `claude-agent-acp` adapter.
    Claude,
    /// Codex, through the `codex-acp` adapter.
    Codex,
    /// Gemini CLI, which speaks ACP natively.
    Gemini,
    /// OpenCode, which speaks ACP natively.
    Opencode,
}

impl Harness {
    /// The program and arguments that start this harness as an ACP agent on stdio.
    ///
    /// Adapters run through `npx -y`: without `-y`, an install prompt would read from
    /// stdin, which carries the protocol.
    fn launch(self) -> (&'static str, &'static [&'static str]) {
        match self {
            Self::Claude => (
                "npx",
                &["-y", "@agentclientprotocol/claude-agent-acp@0.114.0"],
            ),
            Self::Codex => ("npx", &["-y", "@agentclientprotocol/codex-acp@2.12.1"]),
            Self::Gemini => ("gemini", &["--acp"]),
            Self::Opencode => ("opencode", &["acp"]),
        }
    }

    /// What to tell the user when this harness's program is not installed.
    fn install_hint(self) -> &'static str {
        match self {
            Self::Claude => {
                "The claude agent needs Node.js 22 or later. Install it from https://nodejs.org."
            }
            Self::Codex => {
                "The codex agent needs Node.js 20 or later. Install it from https://nodejs.org."
            }
            Self::Gemini => "Install Gemini CLI with `npm install -g @google/gemini-cli`.",
            Self::Opencode => "Install OpenCode from https://opencode.ai.",
        }
    }

    /// Resolves the launch command to a concrete program, or explains how to install it.
    fn command(self) -> anyhow::Result<AcpAgentConfig> {
        self.command_with(find_program)
    }

    fn command_with(
        self,
        find: impl Fn(&str) -> Option<PathBuf>,
    ) -> anyhow::Result<AcpAgentConfig> {
        let (program, args) = self.launch();
        let Some(path) = find(program) else {
            bail!("`{program}` was not found on PATH. {}", self.install_hint());
        };
        Ok(AcpAgentConfig::new(path).args(args.iter().copied()))
    }
}

/// Finds `name` on PATH. On Windows this also tries each PATHEXT extension, because
/// npm installs programs like `npx` and `gemini` as `.cmd` shims, which spawning a bare
/// name does not find.
fn find_program(name: &str) -> Option<PathBuf> {
    let extensions: Vec<String> = if cfg!(windows) {
        std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned())
            .split(';')
            .filter(|ext| !ext.is_empty())
            .map(str::to_owned)
            .collect()
    } else {
        vec![String::new()]
    };
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .flat_map(|dir| {
            extensions
                .iter()
                .map(move |ext| dir.join(format!("{name}{ext}")))
        })
        .find(|candidate| candidate.is_file())
}

/// Something the agent did while handling a prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Event {
    /// A streamed chunk of the agent's reply.
    Message(String),
    /// A streamed chunk of the agent's reasoning.
    Thought(String),
    /// The agent started a tool call.
    ToolCall(String),
    /// fir refused a tool call because it could change something.
    Denied(String),
}

impl Event {
    fn from_update(update: SessionUpdate) -> Option<Self> {
        match update {
            SessionUpdate::AgentMessageChunk(chunk) => text(chunk.content).map(Self::Message),
            SessionUpdate::AgentThoughtChunk(chunk) => text(chunk.content).map(Self::Thought),
            SessionUpdate::ToolCall(call) => Some(Self::ToolCall(call.title)),
            _ => None,
        }
    }
}

fn text(block: ContentBlock) -> Option<String> {
    match block {
        ContentBlock::Text(content) => Some(content.text),
        _ => None,
    }
}

/// Sends one prompt to a fresh session of `harness`, rooted at `cwd`, and waits for the
/// agent to finish its turn.
///
/// The session is read-only: tool calls that only read, search or think are allowed and
/// everything else is rejected.
pub(crate) async fn prompt(
    harness: Harness,
    cwd: &Path,
    prompt: String,
    on_event: impl Fn(Event) + Send + Sync + 'static,
) -> anyhow::Result<StopReason> {
    let transport = AcpAgent::new(harness.command()?);
    let on_event = Arc::new(on_event);
    let on_permission = Arc::clone(&on_event);
    let cwd: PathBuf = cwd.to_path_buf();

    Client
        .v1()
        .on_receive_notification(
            async move |notification: SessionNotification, _cx| {
                if let Some(event) = Event::from_update(notification.update) {
                    on_event(event);
                }
                Ok(())
            },
            agent_client_protocol::on_receive_notification!(),
        )
        .on_receive_request(
            async move |request: RequestPermissionRequest, responder, _cx| {
                let outcome = read_only_policy(request.tool_call.fields.kind, &request.options);
                if !matches!(outcome, RequestPermissionOutcome::Selected(ref s)
                    if is_allow(&request.options, s))
                {
                    let title = request.tool_call.fields.title.unwrap_or_default();
                    on_permission(Event::Denied(title));
                }
                responder.respond(RequestPermissionResponse::new(outcome))
            },
            agent_client_protocol::on_receive_request!(),
        )
        .connect_with(transport, async move |agent: ConnectionTo<Agent>| {
            agent
                .send_request(InitializeRequest::new(ProtocolVersion::V1))
                .block_task()
                .await?;
            let session = agent
                .send_request(NewSessionRequest::new(cwd))
                .block_task()
                .await?;
            let response = agent
                .send_request(PromptRequest::new(
                    session.session_id,
                    vec![ContentBlock::Text(TextContent::new(prompt))],
                ))
                .block_task()
                .await?;
            Ok(response.stop_reason)
        })
        .await
        .map_err(anyhow::Error::from)
}

/// Picks a permission answer that never lets the agent change anything.
///
/// Options are matched by `kind`, never by position or label, and the narrowest
/// matching option wins.
fn read_only_policy(
    kind: Option<ToolKind>,
    options: &[PermissionOption],
) -> RequestPermissionOutcome {
    let allowed = matches!(
        kind,
        Some(ToolKind::Read | ToolKind::Search | ToolKind::Think)
    );
    let preference: &[PermissionOptionKind] = if allowed {
        &[
            PermissionOptionKind::AllowOnce,
            PermissionOptionKind::AllowAlways,
        ]
    } else {
        &[
            PermissionOptionKind::RejectOnce,
            PermissionOptionKind::RejectAlways,
        ]
    };
    preference
        .iter()
        .find_map(|wanted| options.iter().find(|option| option.kind == *wanted))
        .map_or(RequestPermissionOutcome::Cancelled, |option| {
            RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(
                option.option_id.clone(),
            ))
        })
}

fn is_allow(options: &[PermissionOption], selected: &SelectedPermissionOutcome) -> bool {
    options.iter().any(|option| {
        option.option_id == selected.option_id
            && matches!(
                option.kind,
                PermissionOptionKind::AllowOnce | PermissionOptionKind::AllowAlways
            )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> Vec<PermissionOption> {
        [
            ("allow-always", PermissionOptionKind::AllowAlways),
            ("allow", PermissionOptionKind::AllowOnce),
            ("reject", PermissionOptionKind::RejectOnce),
        ]
        .into_iter()
        .map(|(id, kind)| PermissionOption::new(id, id, kind))
        .collect()
    }

    fn selected(outcome: &RequestPermissionOutcome) -> Option<&str> {
        match outcome {
            RequestPermissionOutcome::Selected(s) => Some(&s.option_id.0),
            _ => None,
        }
    }

    #[test]
    fn finds_programs_on_path() {
        assert!(find_program("git").is_some());
        assert!(find_program("fir-no-such-program").is_none());
    }

    #[test]
    fn missing_program_explains_how_to_install_it() {
        let error = match Harness::Claude.command_with(|_| None) {
            Ok(_) => panic!("expected an error"),
            Err(error) => error.to_string(),
        };
        assert!(error.contains("`npx` was not found on PATH"), "{error}");
        assert!(error.contains("Node.js 22"), "{error}");
    }

    #[test]
    fn allows_reads_with_the_narrowest_option() {
        let outcome = read_only_policy(Some(ToolKind::Read), &options());
        assert_eq!(selected(&outcome), Some("allow"));
    }

    #[test]
    fn rejects_edits_and_commands() {
        for kind in [ToolKind::Edit, ToolKind::Execute, ToolKind::Delete] {
            let outcome = read_only_policy(Some(kind), &options());
            assert_eq!(selected(&outcome), Some("reject"), "{kind:?}");
        }
    }

    #[test]
    fn rejects_unknown_kinds() {
        let outcome = read_only_policy(None, &options());
        assert_eq!(selected(&outcome), Some("reject"));
    }

    #[test]
    fn cancels_when_no_reject_option_exists() {
        let only_allow = vec![PermissionOption::new(
            "a",
            "a",
            PermissionOptionKind::AllowOnce,
        )];
        let outcome = read_only_policy(Some(ToolKind::Edit), &only_allow);
        assert!(matches!(outcome, RequestPermissionOutcome::Cancelled));
    }
}
