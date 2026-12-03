//! A person's own connected apps, outside any session: the person in Macro,
//! or an artifact's page acting as the person viewing it.
//!
//! A page reaches its viewer's own connections, never its owner's. It reads
//! at once, with the tools the app marks read-only. It never writes by
//! itself: Macro shows the person the write in its own dialog and, once they
//! confirm, sends the same call with their own session, which is the
//! [`OwnAppCaller::Person`] path. A page at "Can view" writes nothing.
//! Agents, routines and other programs are refused: they reach apps through
//! their session or routine, under its selection and approvals.

use agent_correlation::scope::SessionScope;
use async_trait::async_trait;
use connectors::ConnectorId;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use std::sync::Arc;
use tracing::Instrument as _;

use super::{CallConnectedTool, ConnectedApp, ConnectedTool, ConnectedToolResult};
use crate::domain::CodeModeError;

#[cfg(test)]
mod test;

/// What a request's credential says about who sent it.
#[derive(Clone, Copy, Debug)]
pub struct OwnAppCredential {
    /// The artifact whose page the credential is signed for, if any.
    pub artifact: Option<Uuid>,
    /// The scope the credential signs, if any.
    pub scope: Option<SessionScope>,
    /// Whether a person sent it through their own session in Macro, and no
    /// program did.
    pub person_session: bool,
}

/// Who an admitted request is from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnAppCaller {
    /// The person, through their own session in Macro.
    Person,
    /// An artifact's page, acting as the person viewing it.
    Page {
        /// The artifact document.
        artifact: Uuid,
        /// Whether the viewer can use the page ("Can use" and above), so a
        /// write may be put to them; at "Can view" it is refused.
        can_change: bool,
    },
}

impl OwnAppCaller {
    /// Admit a person's own session and an artifact page's credential;
    /// refuse every other program.
    pub fn admit(credential: OwnAppCredential) -> Result<Self, CodeModeError> {
        match (credential.artifact, credential.scope) {
            (Some(artifact), Some(SessionScope::ArtifactUse)) => Ok(Self::Page {
                artifact,
                can_change: true,
            }),
            (Some(artifact), Some(SessionScope::ArtifactView)) => Ok(Self::Page {
                artifact,
                can_change: false,
            }),
            (Some(_), _) => Err(CodeModeError::Forbidden),
            (None, _) if credential.person_session => Ok(Self::Person),
            (None, _) => Err(CodeModeError::Forbidden),
        }
    }
}

/// An admitted request: the person whose connections it spends, and who
/// sent it.
#[derive(Clone, Debug)]
pub struct OwnAppUse {
    /// The person.
    pub user: MacroUserIdStr<'static>,
    /// Who sent the request.
    pub caller: OwnAppCaller,
}

/// A person's own connections, reached through the harness egress.
#[async_trait]
pub trait OwnAppTools: Send + Sync + 'static {
    /// The apps `user` has a usable connection to.
    async fn connected(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ConnectedApp>, CodeModeError>;
    /// The tools `app` serves.
    async fn tools(
        &self,
        usage: &OwnAppUse,
        app: &ConnectedApp,
    ) -> Result<Vec<ConnectedTool>, CodeModeError>;
    /// Call one of `app`'s tools in the person's account.
    async fn call(
        &self,
        usage: &OwnAppUse,
        app: &ConnectedApp,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError>;
}

/// Admits requests for a person's own connected apps.
#[derive(Clone)]
pub struct OwnAppService {
    tools: Arc<dyn OwnAppTools>,
}

impl OwnAppService {
    /// Bind the egress adapter.
    pub fn new(tools: Arc<dyn OwnAppTools>) -> Self {
        Self { tools }
    }

    /// The connected app `key` names, compared as apps so an alias finds the
    /// app it stands for.
    async fn app(&self, usage: &OwnAppUse, key: &str) -> Result<ConnectedApp, CodeModeError> {
        let wanted = ConnectorId::parse(key).map_err(|_| CodeModeError::NotFound)?;
        self.tools
            .connected(&usage.user)
            .await?
            .into_iter()
            .find(|app| ConnectorId::parse(&app.key).is_ok_and(|id| id == wanted))
            .ok_or(CodeModeError::AppNotConnected)
    }

    /// The apps the person has connected.
    pub async fn apps(&self, usage: &OwnAppUse) -> Result<Vec<ConnectedApp>, CodeModeError> {
        self.tools.connected(&usage.user).await
    }

    /// The tools one of the person's connected apps serves.
    pub async fn tools(
        &self,
        usage: &OwnAppUse,
        key: &str,
    ) -> Result<Vec<ConnectedTool>, CodeModeError> {
        let app = self.app(usage, key).await?;
        self.tools.tools(usage, &app).await
    }

    /// Call one tool of one of the person's connected apps. A page's call
    /// runs only when the app marks the tool read-only. Records who called,
    /// the app, the tool and how it ended; never its arguments or result.
    pub async fn call(
        &self,
        usage: &OwnAppUse,
        key: &str,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError> {
        let (caller, artifact) = match usage.caller {
            OwnAppCaller::Person => ("person", None),
            OwnAppCaller::Page { artifact, .. } => ("page", Some(artifact)),
        };
        let span = tracing::info_span!(
            "connected_app.own_call",
            caller,
            artifact.id = artifact.map(tracing::field::display),
            app.key = %key,
            tool.name = %call.tool,
            tool.read_only = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        let result = async {
            let app = self.app(usage, key).await?;
            if let OwnAppCaller::Page { can_change, .. } = usage.caller {
                let tools = self.tools.tools(usage, &app).await?;
                let read_only = tools
                    .iter()
                    .find(|tool| tool.name == call.tool)
                    .ok_or_else(|| {
                        CodeModeError::Invalid(format!("{} has no tool {}.", app.name, call.tool))
                    })?
                    .read_only;
                tracing::Span::current().record("tool.read_only", read_only);
                match (read_only, can_change) {
                    (true, _) => {}
                    (false, true) => return Err(CodeModeError::ConfirmationRequired),
                    (false, false) => return Err(CodeModeError::ReadOnly),
                }
            }
            self.tools.call(usage, &app, call).await
        }
        .instrument(span.clone())
        .await;
        let outcome = match &result {
            Ok(answer) if answer.is_error => "tool_error",
            Ok(_) => "ok",
            Err(CodeModeError::ConfirmationRequired) => "confirmation_required",
            Err(CodeModeError::ReadOnly) => "read_only",
            Err(CodeModeError::AppNotConnected) => "not_connected",
            Err(CodeModeError::Forbidden | CodeModeError::NotFound | CodeModeError::Invalid(_)) => {
                "refused"
            }
            Err(CodeModeError::ConnectedAppRateLimited { .. }) => "rate_limited",
            Err(_) => "failed",
        };
        span.record("outcome", outcome);
        result
    }
}
