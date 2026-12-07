//! Live Slack workspace reads through Slack's Web API, over the user's Slack
//! connection that the connectors services count (`ApiConnectionsService`).
//!
//! Each listing is one Web API method read by `GET` with a cursor:
//! `conversations.list`, `conversations.members` and `users.list`
//! (docs.slack.dev/reference/methods). Slack answers most refusals with HTTP
//! 200 and `{"ok": false, "error": …}`; [`parse`] turns those into
//! [`SlackSourceError`]s. Bodies are never logged.

use std::sync::Arc;

use http::{HeaderMap, Method, StatusCode};
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::Value;
use url::Url;
use {
    connectors_core::models::ApiHandle, connectors_core::models::ApiRequest,
    connectors_core::models::ConnectorsError, connectors_core::service::ApiConnectionsService,
};

use import_core::models::{
    ImportSource, SlackConversationId, SlackConversationPage, SlackMemberPage, SlackUserPage,
};
use import_core::ports::{SlackSourceError, SlackWorkspaceSession, SlackWorkspaceSource};

mod parse;
#[cfg(test)]
mod test;

/// Slack's Web API root; each method is a path under it.
const WEB_API: &str = "https://slack.com/api/";
/// The page size asked for: Slack's recommended maximum for these methods.
const PAGE_LIMIT: &str = "200";

/// Opens Slack readers over the user's Slack connection, the one the
/// connectors services count.
pub struct SlackApiSource<S> {
    connections: Arc<S>,
}

impl<S: ApiConnectionsService> SlackApiSource<S> {
    /// Read Slack through the host's connectors service.
    pub fn new(connections: Arc<S>) -> Self {
        Self { connections }
    }
}

impl<S: ApiConnectionsService> SlackWorkspaceSource for SlackApiSource<S> {
    type Session = SlackApiSession<S>;

    #[tracing::instrument(name = "import.slack.open", skip_all, err(level = "debug"))]
    async fn open(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Self::Session, SlackSourceError> {
        let app = ImportSource::Slack
            .connector()
            .map_err(|error| SlackSourceError::Other(error.into()))?;
        let handle = self
            .connections
            .connection(user, &app)
            .await
            .map_err(connectors_error)?
            .ok_or(SlackSourceError::NotConnected)?;
        Ok(SlackApiSession {
            connections: self.connections.clone(),
            handle,
        })
    }
}

/// One user's Slack API access, for a discovery or one import batch.
pub struct SlackApiSession<S> {
    connections: Arc<S>,
    handle: ApiHandle,
}

/// A Web API method this source reads.
#[derive(Clone, Copy, Debug)]
enum WebMethod {
    ConversationsList,
    ConversationsMembers,
    UsersList,
}

impl WebMethod {
    /// Its name, the path under [`WEB_API`].
    fn name(self) -> &'static str {
        match self {
            Self::ConversationsList => "conversations.list",
            Self::ConversationsMembers => "conversations.members",
            Self::UsersList => "users.list",
        }
    }
}

impl<S: ApiConnectionsService> SlackApiSession<S> {
    /// `GET` one page of `method` with `query`, and Slack's JSON answer when
    /// it is `ok`.
    #[tracing::instrument(
        name = "import.slack.read",
        skip_all,
        fields(method = method.name(), status = tracing::field::Empty),
        err(level = "debug")
    )]
    async fn read(
        &self,
        method: WebMethod,
        query: &[(&str, &str)],
        cursor: Option<&str>,
    ) -> Result<Value, SlackSourceError> {
        let mut url = Url::parse(WEB_API)
            .and_then(|root| root.join(method.name()))
            .map_err(|error| SlackSourceError::Other(error.into()))?;
        {
            let mut pairs = url.query_pairs_mut();
            pairs.extend_pairs(query).append_pair("limit", PAGE_LIMIT);
            if let Some(cursor) = cursor {
                pairs.append_pair("cursor", cursor);
            }
        }
        let response = self
            .connections
            .call(
                &self.handle,
                ApiRequest {
                    method: Method::GET,
                    url: url.into(),
                    headers: HeaderMap::new(),
                    body: None,
                },
            )
            .await
            .map_err(connectors_error)?;
        tracing::Span::current().record("status", response.status.as_u16());
        let retry_after = response.retry_after();
        if response.status == StatusCode::TOO_MANY_REQUESTS {
            return Err(SlackSourceError::RateLimited { retry_after });
        }
        if !response.status.is_success() {
            return Err(SlackSourceError::Other(anyhow::anyhow!(
                "Slack answered {} with HTTP {}",
                method.name(),
                response.status
            )));
        }
        let value: Value = serde_json::from_str(&response.body).map_err(|_| {
            SlackSourceError::Other(anyhow::anyhow!("Slack sent an answer that is not JSON"))
        })?;
        parse::ok(value, retry_after)
    }
}

impl<S: ApiConnectionsService> SlackWorkspaceSession for SlackApiSession<S> {
    async fn list_conversations(
        &self,
        cursor: Option<&str>,
    ) -> Result<SlackConversationPage, SlackSourceError> {
        let page = self
            .read(
                WebMethod::ConversationsList,
                &[("types", "public_channel"), ("exclude_archived", "false")],
                cursor,
            )
            .await?;
        parse::conversation_page(&page)
    }

    async fn conversation_members(
        &self,
        conversation: &SlackConversationId,
        cursor: Option<&str>,
    ) -> Result<SlackMemberPage, SlackSourceError> {
        let page = self
            .read(
                WebMethod::ConversationsMembers,
                &[("channel", conversation.as_str())],
                cursor,
            )
            .await?;
        parse::member_page(&page)
    }

    async fn list_users(&self, cursor: Option<&str>) -> Result<SlackUserPage, SlackSourceError> {
        let page = self.read(WebMethod::UsersList, &[], cursor).await?;
        parse::user_page(&page)
    }
}

/// A connectors failure as the Slack port's error: a grant that stopped
/// working, or a connection that went away, means connecting Slack again.
fn connectors_error(error: ConnectorsError) -> SlackSourceError {
    match error {
        ConnectorsError::NeedsReauth(_) | ConnectorsError::NotFound(_) => {
            SlackSourceError::NotConnected
        }
        ConnectorsError::MissingScope { needed, .. } => {
            SlackSourceError::MissingScope(needed.join(","))
        }
        other => SlackSourceError::Other(other.into()),
    }
}
