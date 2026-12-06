//! The API connectors' one service: a user's session with an app's server,
//! and a tool call with its one refresh after a stale token.

use std::sync::Arc;

use connect_core::domain::{Error, Grant, models::log_app_id, ports::Grants};
use serde_json::Value;
use tracing::field::Empty;
use uuid::Uuid;

use super::{connector::Connector, models::ToolError, ports::VendorApis, slack_home::SlackHomes};

/// A user's connection to one API connector, opened for one request: the
/// app's server and the grant its tools call the vendor with.
pub struct Session {
    connector: Connector,
    grant: Grant,
}

/// What a `tools/call` came to.
#[derive(Debug)]
pub enum CallOutcome {
    /// The server has no such tool: nothing was called or recorded.
    UnknownTool,
    /// The tool's answer, or its failure in words for the agent.
    Tool(Result<Value, String>),
    /// The connection failed: it needs reauthorization, or the refresh did.
    Failed(Error),
}

/// Serves Connect's own MCP servers over each vendor's API.
pub struct ApiConnectorsService {
    vendors: VendorApis,
    grants: Arc<dyn Grants>,
    homes: Option<SlackHomes>,
}

impl ApiConnectorsService {
    /// Over the vendors' APIs, the users' grants and, where the service
    /// runs with them, Slack Homes.
    pub fn new(vendors: VendorApis, grants: Arc<dyn Grants>, homes: Option<SlackHomes>) -> Self {
        Self {
            vendors,
            grants,
            homes,
        }
    }

    /// The app's server and the user's grant: an unknown app is
    /// [`Error::NotFound`], and every method, `initialize` included, needs a
    /// live connection.
    pub async fn open(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Session, Error> {
        let connector = Connector::of(app_id).ok_or(Error::NotFound)?;
        let grant = self.grants.export(customer_id, user_id, app_id).await?;
        Ok(Session { connector, grant })
    }

    /// `tools/list`'s tools.
    pub fn tools(&self, session: &Session) -> Vec<Value> {
        session.connector.tools()
    }

    /// `initialize`'s `serverInfo`.
    pub fn server_info(&self, session: &Session) -> Value {
        session.connector.server_info()
    }

    /// Calls tool `name`. On a stale token, asks once for a fresh grant and
    /// calls again. Every outcome but an unknown tool is recorded for the
    /// connect funnel and, where there are Slack Homes, the user's Home.
    #[tracing::instrument(
        name = "connect.api_connector.call",
        skip_all,
        fields(
            customer_id = %customer_id,
            app_id = %log_app_id(app_id),
            tool = Empty,
            outcome = Empty,
            refresh_retry = Empty
        )
    )]
    pub async fn call_tool(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        session: Session,
        name: &str,
        arguments: &Value,
    ) -> CallOutcome {
        let span = tracing::Span::current();
        let Session {
            connector,
            mut grant,
        } = session;
        if !connector.has_tool(name) {
            span.record("outcome", "unknown_tool");
            return CallOutcome::UnknownTool;
        }
        // One of the catalog's names, never client text.
        span.record("tool", name);
        let mut retried = false;
        let outcome = loop {
            match connector.call(&self.vendors, &grant, name, arguments).await {
                Ok(value) => break CallOutcome::Tool(Ok(value)),
                Err(ToolError::Failed(text)) => break CallOutcome::Tool(Err(text)),
                Err(ToolError::Unauthorized) => {}
            }
            let recovered = self
                .grants
                .recover_vendor_unauthorized(
                    customer_id,
                    user_id,
                    app_id,
                    &grant.access_token,
                    true,
                    retried,
                )
                .await;
            match recovered {
                Ok(Some(next)) => {
                    grant = next;
                    retried = true;
                }
                Ok(None) => break CallOutcome::Failed(Error::NeedsReauth),
                Err(error) => break CallOutcome::Failed(error),
            }
        };
        span.record(
            "refresh_retry",
            match (&outcome, retried) {
                (CallOutcome::Failed(_), true) => "second_401",
                (CallOutcome::Failed(_), false) => "refresh_failed",
                (_, true) => "success",
                (_, false) => "none",
            },
        );
        let (word, ok) = match &outcome {
            CallOutcome::Tool(Ok(_)) => ("ok", true),
            CallOutcome::Tool(Err(_)) => ("tool_error", false),
            CallOutcome::Failed(Error::NeedsReauth) => ("needs_reauth", false),
            CallOutcome::Failed(_) | CallOutcome::UnknownTool => ("error", false),
        };
        span.record("outcome", word);
        self.record(customer_id, user_id, app_id, name, ok).await;
        outcome
    }

    /// The one place a tool call is recorded: the user's Slack Home, and the
    /// connect funnel.
    async fn record(&self, customer_id: Uuid, user_id: &str, app_id: &str, tool: &str, ok: bool) {
        if let Some(homes) = &self.homes {
            homes.record_call(customer_id, user_id, app_id, tool, ok);
        }
        self.grants
            .record_tool_call(customer_id, user_id, app_id, tool, ok)
            .await;
    }
}

#[cfg(test)]
mod test;
