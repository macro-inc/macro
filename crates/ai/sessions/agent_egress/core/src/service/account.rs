//! An account's own MCP exchanges, outside any session.

use super::actor::{Reach, UNKNOWN_OUTCOME};
use super::*;
use crate::model::{McpCaller, calls_connect_tool, tool_error_result};
use integrations_core::models::Selection;
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::Value;

impl<Sessions, Credentials, Tokens, Forward, Approvals> AccountMcpExchange
    for EgressServiceImpl<Sessions, Credentials, Tokens, Forward, Approvals>
where
    Sessions: SessionAuthority,
    Credentials: McpCredentials,
    Tokens: GithubTokens,
    Forward: Forwarder + 'static,
    Approvals: OwnerApprovals,
{
    /// The same credential resolution and budgeted transport as a session's
    /// call, over everything `user` connected ([`Selection::All`]), so an app
    /// they have not connected, or whose grant died, answers as it would in
    /// a session.
    #[tracing::instrument(skip_all, err, fields(?destination))]
    async fn exchange_own(
        &self,
        user: &MacroUserIdStr<'static>,
        destination: &McpDestination,
        request: Value,
    ) -> Result<Value, EgressError> {
        let (McpDestination::Connected(_) | McpDestination::Custom(_)) = destination else {
            return Err(EgressError::Unroutable(
                "an account reaches only its own connected apps and custom servers".into(),
            ));
        };
        let listing = request["method"] == "tools/list";
        let name = || match destination {
            McpDestination::Connected(slug) => slug.as_str().to_owned(),
            _ => "this MCP server".to_owned(),
        };
        let upstream = match self
            .reach(
                user,
                McpCaller::Account,
                &Selection::All,
                destination,
                listing,
                name,
            )
            .await?
        {
            // A connect tool listed while the app was unusable, called after
            // it was connected: its real tools are listed from now on.
            Reach::Upstream(_) if calls_connect_tool(&request) => {
                return Ok(tool_error_result(format!(
                    "{} is connected now; list its tools again.",
                    name()
                )));
            }
            Reach::Upstream(upstream) => *upstream,
            Reach::Listed(result) => return Ok(result),
            Reach::Refused(text) => return Ok(tool_error_result(text)),
        };
        let transport = self
            .actor_mcp
            .clone()
            .ok_or(EgressError::Unauthenticated("actor transport unavailable"))?;
        match self
            .exchange_upstream(
                transport.as_ref(),
                McpCaller::Account,
                user.clone(),
                upstream,
                destination,
                request,
            )
            .await
        {
            Ok(result) => Ok(result),
            // Refused before it ran: the caller paces and retries it.
            Err(error @ EgressError::RateLimited { .. }) => Err(error),
            Err(error) if !listing => {
                tracing::warn!(?error, "an account's MCP exchange failed");
                Ok(tool_error_result(UNKNOWN_OUTCOME.into()))
            }
            Err(error) => Err(error),
        }
    }
}
