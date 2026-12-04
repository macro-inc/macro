//! Typed GraphQL inbound adapter for an agent teammate's mailbox, as its
//! team's admins see it beside the agent's DM: the mailbox, the messages of
//! its index with their send state, and each message's bodies, read lazily.
//! Every read goes through `team_agents`' oversight, so admission (rollout,
//! team admin, the agent's own team) matches the REST routes. A subscription
//! keeps the view live from id-only hints, re-reading each message as the
//! subscriber. Mail content is untrusted and never recorded in a span.
#![deny(missing_docs)]

mod context;
mod objects;
mod query;
mod subscription;

#[cfg(test)]
mod test;

pub use context::{TeamAgentMailAuthorizer, TeamAgentMailGraphqlContext};
pub use objects::{
    GraphqlTeamAgentMailDirection, GraphqlTeamAgentMailInjectionRisk, GraphqlTeamAgentMailMessage,
    GraphqlTeamAgentMailPage, GraphqlTeamAgentMailSendState, GraphqlTeamAgentMailbox,
    GraphqlTeamAgentMailboxFailure, GraphqlTeamAgentMailboxSetupState,
};
pub use query::{resolve_team_agent_mail_message, resolve_team_agent_mailbox};
pub use subscription::{
    GraphqlTeamAgentMailUpdate, TeamAgentMailHints, TeamAgentMailSubscriptionRoot,
};

use async_graphql::ErrorExtensions;
use team_agents::domain::models::TeamAgentError;

/// An error with the `code` and `retryable` extensions the web reads.
pub(crate) fn coded(
    message: impl Into<String>,
    code: &'static str,
    retryable: bool,
) -> async_graphql::Error {
    async_graphql::Error::new(message.into()).extend_with(|_, extensions| {
        extensions.set("code", code);
        extensions.set("retryable", retryable);
    })
}

/// What a read that may not see the agent or the message answers: nothing,
/// as for a mailbox that doesn't exist. Anything else is an error by fixed
/// code, never the mailbox host's text.
pub(crate) fn hidden_or_error<T>(error: TeamAgentError) -> async_graphql::Result<Option<T>> {
    match error {
        TeamAgentError::NotFound
        | TeamAgentError::NotEnabled
        | TeamAgentError::MessageNotFound
        | TeamAgentError::InvalidAgentId => Ok(None),
        TeamAgentError::InvalidMailPage | TeamAgentError::InvalidCursor => {
            Err(coded("invalid mail page", "BAD_USER_INPUT", false))
        }
        TeamAgentError::MailUnavailable(report) => {
            tracing::warn!(error = ?report, "agent mailbox read failed");
            Err(coded(
                "the agent's mail is unavailable",
                "UNAVAILABLE",
                true,
            ))
        }
        other => {
            tracing::error!(error = ?other, "agent mailbox read failed");
            Err(coded(
                "the agent's mail could not be read",
                "INTERNAL",
                false,
            ))
        }
    }
}
