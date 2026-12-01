//! An agent teammate's own connected apps, outside any session.
//!
//! A teammate is a Macro user of its own, whose scripts call Macro with its
//! own key. Its owner connects apps and custom MCP servers for it, stored
//! under its account like anyone's, and its scripts list and call them here.
//! It acts on its own judgement: it spends only its own connections, so no
//! call waits for anyone's approval. Only a teammate's account is served;
//! a person keeps using their apps through sessions.

use async_trait::async_trait;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use utoipa::ToSchema;

use super::CodeModeError;
use super::connected_apps::{
    CallConnectedTool, ConnectedApp, ConnectedAppRef, ConnectedTool, ConnectedToolResult,
    ConnectedToolSearch, search_across,
};

#[cfg(test)]
mod test;

/// An agent teammate, as the routes need it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Teammate {
    /// The person who invited it, who manages what it may use.
    pub owner: Option<MacroUserIdStr<'static>>,
}

/// Which accounts are agent teammates.
#[async_trait]
pub trait Teammates: Send + Sync + 'static {
    /// The teammate `user` is, if it is one.
    async fn teammate(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Option<Teammate>, CodeModeError>;
}

/// The name of a local stdio MCP server in a teammate image's catalog: 1 to
/// 40 lowercase letters, digits and hyphens.
#[nutype::nutype(
    validate(predicate = |name| (1..=40).contains(&name.len())
        && name.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')),
    derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, AsRef, Display, Serialize, Deserialize)
)]
pub struct StdioServerName(String);

/// Most servers one image's catalog holds.
pub const MAX_STDIO_SERVERS: usize = 100;

/// Longest description a catalog entry carries.
pub const MAX_STDIO_DESCRIPTION_CHARS: usize = 500;

/// One local stdio server the teammate's image can run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StdioCatalogEntry {
    /// Its name in the image's catalog.
    #[schema(value_type = String)]
    pub name: StdioServerName,
    /// What it does, from the catalog.
    pub description: String,
}

/// The image's catalog, as the teammate reports it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StdioCatalog {
    /// Every server the image can run.
    pub catalog: Vec<StdioCatalogEntry>,
}

/// One local stdio server and whether the owner turned it on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct StdioServer {
    /// Its name in the image's catalog.
    #[schema(value_type = String)]
    pub name: StdioServerName,
    /// What it does, from the catalog.
    pub description: String,
    /// Whether the teammate may run it.
    pub enabled: bool,
}

/// Turn a stdio server on or off.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetStdioServer {
    /// Whether the teammate may run it.
    pub enabled: bool,
}

/// The local stdio servers each teammate's image can run, and which its
/// owner turned on. Only a server in the image's catalog can be run at all:
/// the catalog is the allowlist, and the teammate reports it.
#[async_trait]
pub trait StdioServers: Send + Sync + 'static {
    /// The teammate's servers, by name.
    async fn list(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<Vec<StdioServer>, CodeModeError>;
    /// Replace the catalog with `catalog`: servers it leaves out are
    /// forgotten, new ones start off, and the others keep their setting
    /// unless their description changed, which turns them off: the owner
    /// turned on what the old description said.
    /// Answers the servers as they then stand.
    async fn report(
        &self,
        agent: &MacroUserIdStr<'static>,
        catalog: &[StdioCatalogEntry],
    ) -> Result<Vec<StdioServer>, CodeModeError>;
    /// Turn `name` on or off. `false` when the catalog has no such server.
    async fn set_enabled(
        &self,
        agent: &MacroUserIdStr<'static>,
        name: &StdioServerName,
        enabled: bool,
    ) -> Result<bool, CodeModeError>;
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
    stdio: Arc<dyn StdioServers>,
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
    /// Bind the teammate directory, the account's connected apps and the
    /// teammates' stdio servers.
    pub fn new(
        teammates: Arc<dyn Teammates>,
        apps: Arc<dyn OwnConnectedApps>,
        stdio: Arc<dyn StdioServers>,
    ) -> Self {
        Self {
            teammates,
            apps,
            stdio,
        }
    }

    /// Admit only an agent teammate's own account.
    async fn admit(&self, caller: &MacroUserIdStr<'static>) -> Result<(), CodeModeError> {
        match self
            .teammates
            .teammate(caller)
            .await
            .map_err(teammate_outage)?
        {
            Some(_) => Ok(()),
            None => Err(CodeModeError::Forbidden),
        }
    }

    /// The teammate `account` names, when `caller` is its owner. Anyone
    /// else's, or an account that is no teammate, is not found.
    async fn owned(
        &self,
        caller: &MacroUserIdStr<'static>,
        account: &str,
    ) -> Result<MacroUserIdStr<'static>, CodeModeError> {
        let account = MacroUserIdStr::parse_from_str(account)
            .map(CowLike::into_owned)
            .map_err(|_| CodeModeError::NotFound)?;
        let teammate = self
            .teammates
            .teammate(&account)
            .await
            .map_err(teammate_outage)?;
        match teammate {
            Some(Teammate { owner: Some(owner) }) if owner == *caller => Ok(account),
            _ => Err(CodeModeError::NotFound),
        }
    }

    /// The calling teammate's stdio servers.
    #[tracing::instrument(skip_all, err)]
    pub async fn own_stdio_servers(
        &self,
        caller: &MacroUserIdStr<'static>,
    ) -> Result<Vec<StdioServer>, CodeModeError> {
        self.admit(caller).await?;
        self.stdio.list(caller).await.map_err(teammate_outage)
    }

    /// Record the calling teammate's image catalog.
    #[tracing::instrument(skip_all, err, fields(catalog = catalog.catalog.len()))]
    pub async fn report_stdio_catalog(
        &self,
        caller: &MacroUserIdStr<'static>,
        catalog: StdioCatalog,
    ) -> Result<Vec<StdioServer>, CodeModeError> {
        self.admit(caller).await?;
        if catalog.catalog.len() > MAX_STDIO_SERVERS {
            return Err(CodeModeError::Invalid(format!(
                "a catalog holds at most {MAX_STDIO_SERVERS} servers"
            )));
        }
        if catalog
            .catalog
            .iter()
            .any(|entry| entry.description.chars().count() > MAX_STDIO_DESCRIPTION_CHARS)
        {
            return Err(CodeModeError::Invalid(format!(
                "a server's description is at most {MAX_STDIO_DESCRIPTION_CHARS} characters"
            )));
        }
        let mut names: Vec<_> = catalog.catalog.iter().map(|entry| &entry.name).collect();
        names.sort();
        names.dedup();
        if names.len() != catalog.catalog.len() {
            return Err(CodeModeError::Invalid(
                "the catalog names a server twice".to_owned(),
            ));
        }
        self.stdio
            .report(caller, &catalog.catalog)
            .await
            .map_err(teammate_outage)
    }

    /// An owned teammate's stdio servers, for its owner.
    #[tracing::instrument(skip_all, err)]
    pub async fn teammate_stdio_servers(
        &self,
        caller: &MacroUserIdStr<'static>,
        account: &str,
    ) -> Result<Vec<StdioServer>, CodeModeError> {
        let agent = self.owned(caller, account).await?;
        self.stdio.list(&agent).await.map_err(teammate_outage)
    }

    /// Turn an owned teammate's stdio server on or off.
    #[tracing::instrument(skip_all, err, fields(stdio.name = %name, enabled = set.enabled))]
    pub async fn set_teammate_stdio_server(
        &self,
        caller: &MacroUserIdStr<'static>,
        account: &str,
        name: &str,
        set: SetStdioServer,
    ) -> Result<(), CodeModeError> {
        let agent = self.owned(caller, account).await?;
        let name =
            StdioServerName::try_new(name.to_owned()).map_err(|_| CodeModeError::NotFound)?;
        if self
            .stdio
            .set_enabled(&agent, &name, set.enabled)
            .await
            .map_err(teammate_outage)?
        {
            Ok(())
        } else {
            Err(CodeModeError::NotFound)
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
