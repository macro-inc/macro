//! An agent teammate's own connected apps, outside any session.
//!
//! A teammate is a Macro user of its own, whose scripts call Macro with its
//! own key. Its owner connects apps and custom MCP servers for it, stored
//! under its account like anyone's, and its scripts list and call them here.
//! It acts on its own judgement: it spends only its own connections, so no
//! call waits for anyone's approval. Only a teammate's account is served;
//! a person keeps using their apps through sessions.

use async_trait::async_trait;
use macro_user_id::user_id::MacroUserIdStr;
use std::sync::Arc;

use super::CodeModeError;
use super::connected_apps::{
    CallConnectedTool, ConnectedApp, ConnectedAppRef, ConnectedTool, ConnectedToolResult,
    ConnectedToolSearch, search_across,
};

#[cfg(test)]
mod test;

/// Which accounts are agent teammates.
#[async_trait]
pub trait Teammates: Send + Sync + 'static {
    /// Whether `user` is an agent teammate.
    async fn is_teammate(&self, user: &MacroUserIdStr<'static>) -> Result<bool, CodeModeError>;
}

/// An account's own connected apps and custom servers.
#[async_trait]
pub trait OwnConnectedApps: Send + Sync + 'static {
    /// Every app and server `user` connected and can use, without contacting
    /// any of them.
    async fn apps(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ConnectedApp>, CodeModeError>;
    /// The tools `app` serves.
    async fn tools(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectedAppRef,
    ) -> Result<Vec<ConnectedTool>, CodeModeError>;
    /// Call one of `app`'s tools as `user`.
    async fn call(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectedAppRef,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError>;
}

/// Serves a teammate's own connected apps to the teammate.
#[derive(Clone)]
pub struct TeammateAppService {
    teammates: Arc<dyn Teammates>,
    apps: Arc<dyn OwnConnectedApps>,
}

/// An outage on a teammate route, as these routes word it. The cause was
/// logged where it happened; refusals and upstream answers pass unchanged.
fn teammate_outage(error: CodeModeError) -> CodeModeError {
    match error {
        CodeModeError::Unavailable | CodeModeError::Storage(_) | CodeModeError::Task(_) => {
            tracing::error!(error = ?error, "a teammate route's store or directory failed");
            CodeModeError::TeammateAppsUnavailable
        }
        error => error,
    }
}

impl TeammateAppService {
    /// Bind the teammate directory and the account's connected apps.
    pub fn new(teammates: Arc<dyn Teammates>, apps: Arc<dyn OwnConnectedApps>) -> Self {
        Self { teammates, apps }
    }

    /// Admit only an agent teammate's own account.
    async fn admit(&self, caller: &MacroUserIdStr<'static>) -> Result<(), CodeModeError> {
        if self
            .teammates
            .is_teammate(caller)
            .await
            .map_err(teammate_outage)?
        {
            Ok(())
        } else {
            Err(CodeModeError::Forbidden)
        }
    }

    /// The apps and servers the teammate has.
    #[tracing::instrument(skip_all, err, fields(apps = tracing::field::Empty))]
    pub async fn apps(
        &self,
        caller: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ConnectedApp>, CodeModeError> {
        self.admit(caller).await?;
        let apps = self.apps.apps(caller).await.map_err(teammate_outage)?;
        tracing::Span::current().record("apps", apps.len());
        Ok(apps)
    }

    /// The tools one of them serves.
    #[tracing::instrument(skip_all, err, fields(app.kind = ?app.kind, app.key = %app.key))]
    pub async fn tools(
        &self,
        caller: &MacroUserIdStr<'static>,
        app: ConnectedAppRef,
    ) -> Result<Vec<ConnectedTool>, CodeModeError> {
        self.admit(caller).await?;
        self.apps.tools(caller, &app).await.map_err(teammate_outage)
    }

    /// Call one of an app's tools as the teammate.
    #[tracing::instrument(
        skip_all,
        err,
        fields(app.kind = ?app.kind, app.key = %app.key, mcp.tool = %call.tool, mcp.outcome = tracing::field::Empty)
    )]
    pub async fn call(
        &self,
        caller: &MacroUserIdStr<'static>,
        app: ConnectedAppRef,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError> {
        self.admit(caller).await?;
        let result = self
            .apps
            .call(caller, &app, call)
            .await
            .map_err(teammate_outage)?;
        let outcome = if result.is_error { "tool_error" } else { "ok" };
        tracing::Span::current().record("mcp.outcome", outcome);
        Ok(result)
    }

    /// Find tools across every app the teammate has, best first.
    #[tracing::instrument(skip_all, err)]
    pub async fn search_tools(
        &self,
        caller: &MacroUserIdStr<'static>,
        query: &str,
    ) -> Result<ConnectedToolSearch, CodeModeError> {
        self.admit(caller).await?;
        let apps = self.apps.apps(caller).await.map_err(teammate_outage)?;
        let own = Arc::clone(&self.apps);
        let user = caller.clone();
        Ok(search_across(apps, query, move |reference| {
            let own = Arc::clone(&own);
            let user = user.clone();
            async move { own.tools(&user, &reference).await }
        })
        .await)
    }
}
