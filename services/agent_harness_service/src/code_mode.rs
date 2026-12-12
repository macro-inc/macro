//! Composition of code execution credentials with the harness's owner approval gate.
use async_trait::async_trait;
use code_execution_core::{RunEnvironment, SdkEndpoints};
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use {
    agent_code_mode_core::CodeModeError, agent_code_mode_core::ExecutionCredentials,
    agent_code_mode_core::ExecutionIdentity, agent_code_mode_core::IssuedRun,
    agent_code_mode_core::UserExecutionCredentials,
};
use {agent_correlation_core::CorrelationRepository, agent_correlation_core::SessionScope};
use {
    agent_egress_outbound::macro_mcp::MacroApiTokenSigner,
    agent_egress_outbound::macro_mcp::SignedCorrelation,
};
use {agent_inmem_core::tool_gate::NativeToolGate, agent_inmem_core::tool_gate::NativeToolVerdict};

pub struct RunCredentials {
    pub signer: MacroApiTokenSigner,
    pub correlations: agent_correlation_outbound::PgCorrelationRepository,
    pub gate: Arc<dyn NativeToolGate>,
    pub endpoints: SdkEndpoints,
    pub scopes: Arc<dyn SessionScopes>,
}

/// Which narrower scope a session's code runs in, decided where its
/// credential is minted. Every service that accepts the credential refuses
/// requests outside it.
#[async_trait]
pub trait SessionScopes: Send + Sync + 'static {
    /// The scope of `session`'s code, if narrower than its person's access.
    async fn scope(&self, session: uuid::Uuid) -> Result<Option<SessionScope>, rootcause::Report>;
}

/// Suggestion generation sessions read, and write only through their own
/// tools and email drafts, until they are deleted: one whose turn ended but
/// is still being stopped, or whose delete was given up, keeps the scope. A
/// background run whose suggestion sends nothing reaches nobody.
pub struct HarnessScopes {
    pub generations: Arc<dyn suggestions_core::ports::GenerationSessions>,
    pub runs: Arc<dyn suggestions_core::ports::RunScopes>,
}

#[async_trait]
impl SessionScopes for HarnessScopes {
    async fn scope(&self, session: uuid::Uuid) -> Result<Option<SessionScope>, rootcause::Report> {
        if self.generations.undeleted(session).await? {
            return Ok(Some(SessionScope::Generation));
        }
        Ok(self
            .runs
            .sends_nothing(session)
            .await?
            .then_some(SessionScope::NoSend))
    }
}

/// The scope of `session`'s code; when it can't be told, no code runs.
async fn scope_of(
    scopes: &dyn SessionScopes,
    session: uuid::Uuid,
) -> Result<Option<SessionScope>, CodeModeError> {
    scopes.scope(session).await.map_err(|error| {
        tracing::error!(?error, "could not read a session's scope");
        CodeModeError::Unavailable
    })
}

/// Native tools a scoped session may call: code mode's, which reach the API
/// through its scoped credential, and finding and reading tools.
fn native_tool_allowed(scope: SessionScope, tool: &str) -> bool {
    match scope {
        SessionScope::Generation | SessionScope::NoSend | SessionScope::DryRun => matches!(
            tool,
            "ExecuteCode"
                | "DescribeCodeTools"
                | "ReadCodeDocs"
                | "SearchTools"
                | "LoadTools"
                | "ReadToolResult"
        ),
        // No session runs for an artifact's page yet; when one does, its
        // tools are decided then.
        SessionScope::ArtifactView | SessionScope::ArtifactUse => false,
    }
}

/// [`NativeToolGate`] that refuses a scoped session's native tools outside
/// its scope before asking `inner`.
pub struct ScopedToolGate {
    pub inner: Arc<dyn NativeToolGate>,
    pub scopes: Arc<dyn SessionScopes>,
}

impl NativeToolGate for ScopedToolGate {
    fn check<'a>(
        &'a self,
        session: agent_session_core::model::AgentSessionId,
        tool: &'a str,
        arguments: &'a serde_json::Value,
    ) -> std::pin::Pin<Box<dyn Future<Output = NativeToolVerdict> + Send + 'a>> {
        Box::pin(async move {
            match self.scopes.scope(session.as_uuid()).await {
                Ok(Some(scope)) if !native_tool_allowed(scope, tool) => NativeToolVerdict::Refuse(
                    format!("This session can't use {tool}; it works through code only."),
                ),
                Ok(_) => self.inner.check(session, tool, arguments).await,
                Err(error) => {
                    tracing::error!(?error, "could not read a session's scope");
                    NativeToolVerdict::Refuse(SCOPE_UNREAD.to_owned())
                }
            }
        })
    }

    /// A scoped session calls no remote MCP server's tool directly
    /// (connected apps, custom servers, previews): the egress proxy that
    /// carries the call knows nothing of the scope, and a tool's read-only
    /// hint is its server's own claim. Its code's route to connected apps is
    /// refused by the scope too.
    fn refuse_remote_mcp<'a>(
        &'a self,
        session: agent_session_core::model::AgentSessionId,
        tool: &'a str,
    ) -> std::pin::Pin<Box<dyn Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async move {
            match self.scopes.scope(session.as_uuid()).await {
                Ok(Some(_)) => Some(format!(
                    "This session can't use {tool}; it reaches no app outside Macro."
                )),
                Ok(None) => self.inner.refuse_remote_mcp(session, tool).await,
                Err(error) => {
                    tracing::error!(?error, "could not read a session's scope");
                    Some(SCOPE_UNREAD.to_owned())
                }
            }
        })
    }
}

/// What the model hears when a session's scope can't be read.
const SCOPE_UNREAD: &str = "Whether this tool may run could not be checked; nothing was done.";

#[async_trait]
impl ExecutionCredentials for RunCredentials {
    async fn approve(
        &self,
        identity: &ExecutionIdentity,
        source: &str,
        cancel: CancellationToken,
    ) -> Result<MacroUserIdStr<'static>, CodeModeError> {
        approve_run(self.gate.as_ref(), identity, source, &cancel).await
    }

    async fn issue(
        &self,
        identity: &ExecutionIdentity,
        actor: MacroUserIdStr<'static>,
        gated: bool,
        _cancel: CancellationToken,
    ) -> Result<IssuedRun, CodeModeError> {
        let scope = scope_of(self.scopes.as_ref(), identity.session.as_uuid()).await?;
        let correlation = self
            .correlations
            .create(
                identity.session.as_uuid(),
                identity.agent_id.as_uuid(),
                scope,
            )
            .await
            .map_err(|error| {
                tracing::error!(?error, "could not persist code-mode correlation");
                CodeModeError::Unavailable
            })?;
        // No refresh credential. Covers the 30-second queue/run deadline plus
        // clock margin; a normal user token expires rather than revoking on exit.
        let token = self
            .signer
            .mint_for_agent(
                &actor,
                60,
                Some(identity.agent_id.as_uuid()),
                None,
                None,
                Some(SignedCorrelation {
                    id: correlation,
                    scope,
                    // The gate sets this for runs it gated.
                    permission_gated: gated,
                }),
            )
            .await
            .map_err(|error| {
                tracing::error!(?error, "could not mint execution credential");
                CodeModeError::Unavailable
            })?;
        Ok(IssuedRun {
            environment: RunEnvironment {
                token,
                endpoints: self.endpoints.clone(),
                session_id: Some(identity.session.as_uuid()),
                execution_id: Some(identity.execution.as_uuid()),
                unattended: None,
                sdk_language: false,
            },
            acting_user: actor,
        })
    }
}

/// Credentials for public MCP runs: the signed-in user, with no session, and
/// the agent the run's posts are attributed to: an agent caller (a self-hosted
/// agent's call through egress) as itself, any other caller as the Macro bot,
/// labelled with the MCP client's name - the same attribution the direct MCP
/// tools give. The MCP client asks the user before each tool call, so there is
/// no owner gate.
pub struct UserRunCredentials {
    pub signer: MacroApiTokenSigner,
    pub correlations: agent_correlation_outbound::PgCorrelationRepository,
    pub endpoints: SdkEndpoints,
    pub scopes: Arc<dyn SessionScopes>,
}

#[async_trait]
impl UserExecutionCredentials for UserRunCredentials {
    async fn issue(
        &self,
        user: &MacroUserIdStr<'static>,
        caller: &ai_toolset::ToolCaller,
        session: Option<uuid::Uuid>,
        gated: bool,
    ) -> Result<RunEnvironment, CodeModeError> {
        let agent = match caller {
            ai_toolset::ToolCaller::Agent(agent) => *agent,
            ai_toolset::ToolCaller::McpClient { .. } | ai_toolset::ToolCaller::ApiKey => {
                bot_id::MACRO_AI_BOT_ID
            }
        };
        let correlation = match session {
            Some(session) => {
                let scope = scope_of(self.scopes.as_ref(), session).await?;
                let id = self
                    .correlations
                    .create(session, agent.as_uuid(), scope)
                    .await
                    .map_err(|error| {
                        tracing::error!(?error, "could not persist code-mode correlation");
                        CodeModeError::Unavailable
                    })?;
                Some(SignedCorrelation {
                    id,
                    scope,
                    permission_gated: gated,
                })
            }
            None => None,
        };
        // Same lifetime as session runs: the 30-second deadline plus clock margin.
        let token = self
            .signer
            .mint_for_agent(
                user,
                60,
                Some(agent.as_uuid()),
                caller.via().map(str::to_owned),
                None,
                correlation,
            )
            .await
            .map_err(|error| {
                tracing::error!(?error, "could not mint execution credential");
                CodeModeError::Unavailable
            })?;
        Ok(RunEnvironment {
            token,
            endpoints: self.endpoints.clone(),
            session_id: None,
            execution_id: None,
            unattended: None,
            sdk_language: false,
        })
    }
}

pub use code_execution_core::sdk_endpoints;

pub mod connected_apps;
pub mod images;
pub mod permissions;
pub mod review_origins;
pub mod reviews;
pub mod teammate_apps;
pub mod ui_commands;
pub mod user_programs;

async fn approve_run(
    gate: &dyn NativeToolGate,
    identity: &ExecutionIdentity,
    source: &str,
    cancel: &CancellationToken,
) -> Result<macro_user_id::user_id::MacroUserIdStr<'static>, CodeModeError> {
    let args = serde_json::json!({"source": source, "acting_as": identity.acting_as, "turn_id": identity.turn});
    let verdict = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(CodeModeError::Forbidden),
        verdict = async { gate.check(identity.session, "ExecuteCode", &args).await } => verdict,
    };
    match verdict {
        NativeToolVerdict::Run => Err(CodeModeError::Forbidden),
        NativeToolVerdict::RunAs(actor) => Ok(actor),
        NativeToolVerdict::Refuse(message) => Err(CodeModeError::Invalid(message)),
    }
}
#[cfg(test)]
mod test;
