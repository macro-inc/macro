//! Viewer-scoped reads, composed under `GraphqlUser` in `complete_graph`.

use async_graphql::{Context, ID};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};

use crate::{
    TeamAgentMailGraphqlContext, hidden_or_error,
    objects::{GraphqlTeamAgentMailMessage, GraphqlTeamAgentMailbox, Reader, parse_message_key},
};

/// The mailbox of the agent teammate `agent_id` as `viewer` sees it; null
/// unless the viewer is an admin or the owner of the agent's team and agent
/// teammates are on for them.
#[tracing::instrument(skip_all, err(Debug), name = "team_agent_mail.graphql.mailbox")]
pub async fn resolve_team_agent_mailbox(
    ctx: &Context<'_>,
    viewer: &MacroUserIdStr<'static>,
    agent_id: ID,
) -> async_graphql::Result<Option<GraphqlTeamAgentMailbox>> {
    let Ok(agent) = MacroUserIdStr::parse_from_str(agent_id.as_str()) else {
        return Ok(None);
    };
    let reader = Reader {
        viewer: viewer.clone(),
        agent: agent.into_owned(),
    };
    let reads = &ctx.data::<TeamAgentMailGraphqlContext>()?.0;
    match reads
        .mailbox(reader.viewer.clone(), reader.agent.clone())
        .await
    {
        Ok(mailbox) => Ok(Some(GraphqlTeamAgentMailbox { reader, mailbox })),
        Err(error) => hidden_or_error(error),
    }
}

/// One message of an agent teammate's mailbox by its global `id`, as
/// `viewer` sees it; null when it is gone or hidden from them.
#[tracing::instrument(skip_all, err(Debug), name = "team_agent_mail.graphql.message")]
pub async fn resolve_team_agent_mail_message(
    ctx: &Context<'_>,
    viewer: &MacroUserIdStr<'static>,
    id: ID,
) -> async_graphql::Result<Option<GraphqlTeamAgentMailMessage>> {
    let Some((agent, message_id)) = parse_message_key(id.as_str()) else {
        return Ok(None);
    };
    let reader = Reader {
        viewer: viewer.clone(),
        agent,
    };
    let reads = &ctx.data::<TeamAgentMailGraphqlContext>()?.0;
    match reads
        .entry(reader.viewer.clone(), reader.agent.clone(), message_id)
        .await
    {
        Ok(entry) => Ok(Some(GraphqlTeamAgentMailMessage::new(reader, entry))),
        Err(error) => hidden_or_error(error),
    }
}
