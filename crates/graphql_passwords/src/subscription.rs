//! `passwordVaultUpdates`: live metadata changes, re-read as the subscriber.

use std::sync::Arc;

use async_graphql::{Context, ID, Subscription, Union};
use futures::Stream;
use graphql_common::GraphqlCacheDeletion;
use password_events::vault::PasswordVaultTopicEvent;
use password_realtime::domain::VaultHints;
use passwords::domain::{
    agent::{AgentError, service::review::ReviewQuery},
    models::{Actor, Error, ItemId, TeamId},
};
use uuid::Uuid;

use crate::{
    PasswordsGraphqlContext,
    objects::{
        GrantTargets, GraphqlPasswordAgentAccessRequest, GraphqlPasswordFolder, GraphqlPasswordItem,
    },
    query::vault_scope,
};

const ITEM_TYPE: &str = "PasswordItem";
const FOLDER_TYPE: &str = "PasswordFolder";
/// Agents one item's review lists when a hint names a request.
const REQUEST_LOOKUP_LIMIT: u8 = 100;

/// The process's vault hint fan-out, supplied by the composition root.
#[derive(Clone)]
pub struct PasswordVaultHints(pub Arc<dyn VaultHints>);

/// One change in a vault: an entity as the subscriber now sees it, or a
/// deletion of one they can no longer see.
#[derive(Union)]
#[graphql(name = "PasswordVaultUpdate")]
pub enum GraphqlPasswordVaultUpdate {
    /// An item, created or changed.
    Item(GraphqlPasswordItem),
    /// A folder, created or changed.
    Folder(GraphqlPasswordFolder),
    /// An agent's request, created or decided.
    AgentAccessRequest(GraphqlPasswordAgentAccessRequest),
    /// An item or folder gone, or hidden from the subscriber now.
    Deletion(GraphqlCacheDeletion),
}

/// Why a subscription stops.
enum Stop {
    /// The subscriber lost the vault (membership, rollout, or account).
    Lost,
    /// A read failed; the client resubscribes and re-reads.
    Failed(async_graphql::Error),
}

/// Vault subscriptions, merged into the complete schema's subscription root.
#[derive(Default)]
pub struct PasswordsSubscriptionRoot;

#[Subscription]
impl PasswordsSubscriptionRoot {
    /// Changes to the vault `vaultId` as the authenticated person sees them,
    /// metadata only: each payload is the items, folders and agent requests
    /// that changed, re-read as them, or deletions of those they can no longer
    /// see. Changes made while not subscribed are not replayed: subscribe
    /// before reading the vault and read it again after every (re)subscribe.
    /// The stream ends with an error when the person loses the vault or falls
    /// behind.
    async fn password_vault_updates(
        &self,
        ctx: &Context<'_>,
        vault_id: ID,
    ) -> async_graphql::Result<
        impl Stream<Item = async_graphql::Result<Vec<GraphqlPasswordVaultUpdate>>> + 'static,
    > {
        let (actor, team) = vault_scope(ctx, &vault_id)?
            .ok_or_else(|| crate::coded("vault not found", "NOT_FOUND", false))?;
        let services = ctx.data::<PasswordsGraphqlContext>()?.clone();
        // Admission first: a non-member never holds a subscription.
        services
            .vault
            .folders(&actor, team)
            .await
            .map_err(crate::vault_error)?;
        let hints = ctx.data::<PasswordVaultHints>()?.0.subscribe(team.0);

        Ok(async_stream::stream! {
            let (mut receiver, exit) = hints.into_parts();
            while let Some(hint) = receiver.recv().await {
                match updates(&services, &actor, team, hint).await {
                    Ok(updates) if updates.is_empty() => {}
                    Ok(updates) => yield Ok(updates),
                    Err(Stop::Lost) => {
                        yield Err(crate::coded("vault not found", "NOT_FOUND", false));
                        return;
                    }
                    Err(Stop::Failed(error)) => {
                        yield Err(error);
                        return;
                    }
                }
            }
            let reason = exit.await.ok();
            tracing::debug!(vault_id = %team.0, ?reason, "password vault subscription ended");
            yield Err(crate::coded(
                "password vault updates ended; resubscribe and read the vault again",
                "UNAVAILABLE",
                true,
            ));
        })
    }
}

/// One hint's changes, re-read as the subscriber.
#[tracing::instrument(skip_all, name = "passwords.realtime.deliver", fields(vault_id = %team.0, kind = tracing::field::Empty, updates = tracing::field::Empty))]
async fn updates(
    services: &PasswordsGraphqlContext,
    actor: &Actor,
    team: TeamId,
    hint: PasswordVaultTopicEvent,
) -> Result<Vec<GraphqlPasswordVaultUpdate>, Stop> {
    // Every hint rechecks the vault itself, and folder hints need the list.
    let folders = match services.vault.folders(actor, team).await {
        Ok(folders) => folders,
        Err(Error::NotFound | Error::Forbidden) => return Err(Stop::Lost),
        Err(error) => return Err(Stop::Failed(crate::vault_error(error))),
    };
    let targets = Arc::new(GrantTargets::default());
    let mut out = Vec::new();
    match hint {
        PasswordVaultTopicEvent::ItemsChanged(metadata) => {
            tracing::Span::current().record("kind", "items");
            for item in metadata.item_ids {
                out.push(item_update(services, actor, team, ItemId(item), &targets).await?);
            }
        }
        PasswordVaultTopicEvent::FoldersChanged(metadata) => {
            tracing::Span::current().record("kind", "folders");
            for id in metadata.folder_ids {
                out.push(match folders.iter().find(|folder| folder.id == id) {
                    Some(folder) => {
                        GraphqlPasswordVaultUpdate::Folder(GraphqlPasswordFolder(folder.clone()))
                    }
                    None => GraphqlPasswordVaultUpdate::Deletion(GraphqlCacheDeletion::new(
                        FOLDER_TYPE,
                        ID(id.to_string()),
                    )),
                });
            }
        }
        PasswordVaultTopicEvent::AgentAccessChanged(metadata) => {
            tracing::Span::current().record("kind", "agent_access");
            let item = ItemId(metadata.item_id);
            out.push(item_update(services, actor, team, item, &targets).await?);
            if let Some(request) = metadata.request_id {
                out.extend(request_update(services, actor, team, item, request).await?);
            }
        }
    }
    tracing::Span::current().record("updates", out.len());
    Ok(out)
}

async fn item_update(
    services: &PasswordsGraphqlContext,
    actor: &Actor,
    team: TeamId,
    item: ItemId,
    targets: &Arc<GrantTargets>,
) -> Result<GraphqlPasswordVaultUpdate, Stop> {
    match services.vault.vault_item(actor, team, item).await {
        Ok(found) => Ok(GraphqlPasswordVaultUpdate::Item(GraphqlPasswordItem::new(
            found,
            actor.clone(),
            targets.clone(),
        ))),
        Err(Error::NotFound | Error::Forbidden) => Ok(GraphqlPasswordVaultUpdate::Deletion(
            GraphqlCacheDeletion::new(ITEM_TYPE, ID(item.0.to_string())),
        )),
        Err(error) => Err(Stop::Failed(crate::vault_error(error))),
    }
}

/// The request as a reviewer sees it; nothing for anyone who may not review it.
async fn request_update(
    services: &PasswordsGraphqlContext,
    actor: &Actor,
    team: TeamId,
    item: ItemId,
    request: Uuid,
) -> Result<Option<GraphqlPasswordVaultUpdate>, Stop> {
    let page = services
        .agents
        .pending_requests(
            actor,
            team,
            Ok(ReviewQuery::Item {
                item,
                limit: REQUEST_LOOKUP_LIMIT,
                after: None,
            }),
        )
        .await;
    match page {
        Ok(page) => Ok(page
            .requests
            .iter()
            .find(|state| state.request_id == Some(request))
            .and_then(|state| GraphqlPasswordAgentAccessRequest::from_state(team, state))
            .map(GraphqlPasswordVaultUpdate::AgentAccessRequest)),
        Err(AgentError::NotFound | AgentError::Forbidden) => Ok(None),
        Err(error) => Err(Stop::Failed(crate::agent_error(error))),
    }
}
