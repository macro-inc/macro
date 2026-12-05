//! `teamAgentMailUpdates`: live changes to an agent's mailbox index, re-read
//! as the subscriber.

use std::sync::Arc;

use agent_mail_realtime::domain::{MailHint, MailHints};
use async_graphql::{Context, ID, Subscription, Union};
use futures::Stream;
use graphql_common::{GraphqlCacheDeletion, require_authenticated_user};
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use team_agents::domain::models::TeamAgentError;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;

use crate::{
    TeamAgentMailGraphqlContext, coded,
    context::TeamAgentMailReads,
    objects::{GraphqlTeamAgentMailMessage, MESSAGE_TYPE, Reader, message_key},
};

/// The process's agent mail hint fan-out, supplied by the composition root.
#[derive(Clone)]
pub struct TeamAgentMailHints(pub Arc<dyn MailHints>);

/// One change in an agent's mailbox: a message as the subscriber now sees
/// it, or a deletion of one that is gone.
#[derive(Union)]
#[graphql(name = "TeamAgentMailUpdate")]
pub enum GraphqlTeamAgentMailUpdate {
    /// A message, created or changed.
    Message(Box<GraphqlTeamAgentMailMessage>),
    /// A message gone from the mailbox: a cancelled queued send, or a queued
    /// send that went out under its provider id.
    Deletion(GraphqlCacheDeletion),
}

/// Why a subscription stops.
enum Stop {
    /// The subscriber can no longer see the mailbox (no longer the team's
    /// admin, the agent gone, or agent teammates off).
    Lost,
    /// A read failed; the client resubscribes and reads again.
    Failed(async_graphql::Error),
}

fn not_found() -> async_graphql::Error {
    coded("mailbox not found", "NOT_FOUND", false)
}

/// What ends a subscription for a read that failed: anything that hides the
/// mailbox is `Lost`, the rest an error by fixed code.
fn stop(error: TeamAgentError) -> Stop {
    match error {
        TeamAgentError::NotFound | TeamAgentError::NotEnabled | TeamAgentError::InvalidAgentId => {
            Stop::Lost
        }
        TeamAgentError::MailUnavailable(report) => {
            tracing::warn!(error = ?report, "agent mailbox read failed");
            Stop::Failed(coded(
                "the agent's mail is unavailable",
                "UNAVAILABLE",
                true,
            ))
        }
        other => {
            tracing::error!(error = ?other, "agent mailbox read failed");
            Stop::Failed(coded(
                "the agent's mail could not be read",
                "INTERNAL",
                false,
            ))
        }
    }
}

/// Agent mailbox subscriptions, merged into the complete schema's
/// subscription root.
#[derive(Default)]
pub struct TeamAgentMailSubscriptionRoot;

#[Subscription]
impl TeamAgentMailSubscriptionRoot {
    /// Changes to the mailbox of the agent teammate `agentId` as the
    /// authenticated person sees it; only its team's admins and owner may
    /// subscribe. Each payload is the messages whose index entries were
    /// created or changed, re-read as them, and deletions of those gone.
    /// Changes made while not subscribed are not replayed: subscribe before
    /// reading the mailbox, and read it again after every (re)subscribe. The
    /// stream ends with `NOT_FOUND` when the person can no longer see the
    /// mailbox, and with a retryable error when a read fails or it falls
    /// behind.
    async fn team_agent_mail_updates(
        &self,
        ctx: &Context<'_>,
        agent_id: ID,
    ) -> async_graphql::Result<
        impl Stream<Item = async_graphql::Result<Vec<GraphqlTeamAgentMailUpdate>>> + 'static,
    > {
        let viewer = require_authenticated_user(ctx)?;
        let agent = MacroUserIdStr::parse_from_str(agent_id.as_str())
            .map_err(|_| not_found())?
            .into_owned();
        let reads = ctx.data::<TeamAgentMailGraphqlContext>()?.0.clone();
        // Admission first: anyone who may not read the mailbox never holds a
        // subscription.
        if let Err(error) = reads.mailbox(viewer.clone(), agent.clone()).await {
            return Err(match stop(error) {
                Stop::Lost => not_found(),
                Stop::Failed(error) => error,
            });
        }
        let hints = ctx.data::<TeamAgentMailHints>()?.0.subscribe(agent.clone());
        let reader = Reader { viewer, agent };

        Ok(async_stream::stream! {
            let (mut receiver, exit) = hints.into_parts();
            while let Some(hint) = receiver.recv().await {
                match updates(reads.as_ref(), &reader, hint).await {
                    Ok(updates) if updates.is_empty() => {}
                    Ok(updates) => yield Ok(updates),
                    Err(Stop::Lost) => {
                        yield Err(not_found());
                        return;
                    }
                    Err(Stop::Failed(error)) => {
                        yield Err(error);
                        return;
                    }
                }
            }
            let reason = exit.await.ok();
            tracing::debug!(?reason, "team agent mail subscription ended");
            yield Err(coded(
                "mailbox updates ended; resubscribe and read the mailbox again",
                "UNAVAILABLE",
                true,
            ));
        })
    }
}

/// One hint's messages, each re-read as the subscriber, in the hint's order.
#[tracing::instrument(
    skip_all,
    name = "team_agent_mail.realtime.deliver",
    fields(
        agent_id = %agent_credentials::telemetry_id(reader.agent.as_ref()),
        hint_ids = hint.message_ids.len(),
        updates = tracing::field::Empty,
    )
)]
async fn updates(
    reads: &dyn TeamAgentMailReads,
    reader: &Reader,
    hint: MailHint,
) -> Result<Vec<GraphqlTeamAgentMailUpdate>, Stop> {
    // Follow the trace of the change that published the hint across Kafka.
    if let Some(origin) = hint.origin {
        tracing::Span::current().add_link(origin);
    }
    let mut out = Vec::with_capacity(hint.message_ids.len());
    for message_id in hint.message_ids {
        let read = reads
            .entry(
                reader.viewer.clone(),
                reader.agent.clone(),
                message_id.clone(),
            )
            .await;
        out.push(match read {
            Ok(entry) => GraphqlTeamAgentMailUpdate::Message(Box::new(
                GraphqlTeamAgentMailMessage::new(reader.clone(), entry),
            )),
            Err(TeamAgentError::MessageNotFound) => GraphqlTeamAgentMailUpdate::Deletion(
                GraphqlCacheDeletion::new(MESSAGE_TYPE, message_key(&reader.agent, &message_id)),
            ),
            Err(error) => return Err(stop(error)),
        });
    }
    tracing::Span::current().record("updates", out.len());
    Ok(out)
}
