//! `passwordVaultUpdates`: live metadata changes, re-read as the subscriber.

use std::{future::Future, sync::Arc};

use async_graphql::{Context, ID, Subscription, Union};
use broadcast::BroadcastSubscription;
use futures::Stream;
use graphql_common::GraphqlCacheDeletion;
use macro_user_id::user_id::MacroUserIdStr;
use password_events::vault::PasswordVaultTopicEvent;
use password_realtime::domain::{VaultHint, VaultHints};
use passwords::domain::{
    agent::{AgentAccessRequestPage, AgentError, service::review::ReviewQuery},
    models::{Actor, Error, Folder, ItemId, TeamId, VaultItem},
};
use tracing_opentelemetry::OpenTelemetrySpanExt as _;
use uuid::Uuid;

use crate::{
    PasswordsGraphqlContext,
    mutation::{FOLDER_TYPE, ITEM_TYPE},
    objects::{
        GrantTargets, GraphqlPasswordAgentAccessRequest, GraphqlPasswordFolder, GraphqlPasswordItem,
    },
    query::vault_scope,
};

const REQUEST_TYPE: &str = "PasswordAgentAccessRequest";
/// Agents per review page when a hint names a request.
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

/// The reads a vault subscription runs again for each hint, as its
/// subscriber: the seam its tests stand in for.
pub(crate) trait VaultReads: Send + Sync + 'static {
    /// Admission alone: rollout, a human account, membership.
    fn vault_member(
        &self,
        actor: &Actor,
        team: TeamId,
    ) -> impl Future<Output = Result<(), Error>> + Send;
    /// One item as the subscriber sees it.
    fn vault_item(
        &self,
        actor: &Actor,
        team: TeamId,
        item: ItemId,
    ) -> impl Future<Output = Result<VaultItem, Error>> + Send;
    /// The vault's folders.
    fn folders(
        &self,
        actor: &Actor,
        team: TeamId,
    ) -> impl Future<Output = Result<Vec<Folder>, Error>> + Send;
    /// One page of every agent's review state on an item, by agent.
    fn item_review_page(
        &self,
        actor: &Actor,
        team: TeamId,
        item: ItemId,
        after: Option<MacroUserIdStr<'static>>,
    ) -> impl Future<Output = Result<AgentAccessRequestPage, AgentError>> + Send;
}

impl VaultReads for PasswordsGraphqlContext {
    async fn vault_member(&self, actor: &Actor, team: TeamId) -> Result<(), Error> {
        self.vault.vault_member(actor, team).await
    }
    async fn vault_item(
        &self,
        actor: &Actor,
        team: TeamId,
        item: ItemId,
    ) -> Result<VaultItem, Error> {
        self.vault.vault_item(actor, team, item).await
    }
    async fn folders(&self, actor: &Actor, team: TeamId) -> Result<Vec<Folder>, Error> {
        self.vault.folders(actor, team).await
    }
    async fn item_review_page(
        &self,
        actor: &Actor,
        team: TeamId,
        item: ItemId,
        after: Option<MacroUserIdStr<'static>>,
    ) -> Result<AgentAccessRequestPage, AgentError> {
        self.agents
            .pending_requests(
                actor,
                team,
                Ok(ReviewQuery::Item {
                    item,
                    limit: REQUEST_LOOKUP_LIMIT,
                    after,
                }),
            )
            .await
    }
}

/// Vault subscriptions, merged into the complete schema's subscription root.
#[derive(Default)]
pub struct PasswordsSubscriptionRoot;

#[Subscription]
impl PasswordsSubscriptionRoot {
    /// Changes to the vault `vaultId` as the authenticated person sees them,
    /// metadata only: each payload is the items, folders and agent requests
    /// that changed, re-read as them, or deletions of those they can no longer
    /// see. The first payload is empty and says the subscription is
    /// listening: changes made before it are not replayed, so read the vault
    /// after it, and again after every resubscribe. The stream ends with an
    /// error when the person loses the vault or falls behind.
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
        // Listen before admission, so a change committed while admission runs
        // is still heard; a refused subscriber drops what it heard.
        let hints = ctx.data::<PasswordVaultHints>()?.0.subscribe(team.0);
        services
            .vault
            .vault_member(&actor, team)
            .await
            .map_err(crate::vault_error)?;

        Ok(vault_update_stream(Arc::new(services), actor, team, hints))
    }
}

/// The updates one admitted subscriber hears: an empty listening frame, then
/// each hint re-read as them. Ends with an error when they lose the vault, a
/// read fails, or the fan-out closes them (they fell behind).
pub(crate) fn vault_update_stream<Reads: VaultReads>(
    reads: Arc<Reads>,
    actor: Actor,
    team: TeamId,
    hints: BroadcastSubscription<VaultHint>,
) -> impl Stream<Item = async_graphql::Result<Vec<GraphqlPasswordVaultUpdate>>> + 'static {
    async_stream::stream! {
        // Listening: the client reads the vault after this frame.
        yield Ok(Vec::new());
        let (mut receiver, exit) = hints.into_parts();
        while let Some(hint) = receiver.recv().await {
            match updates(reads.as_ref(), &actor, team, hint).await {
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
    }
}

/// One hint's changes, re-read as the subscriber.
#[tracing::instrument(skip_all, name = "passwords.realtime.deliver", fields(vault_id = %team.0, kind = tracing::field::Empty, updates = tracing::field::Empty))]
async fn updates<Reads: VaultReads>(
    reads: &Reads,
    actor: &Actor,
    team: TeamId,
    hint: VaultHint,
) -> Result<Vec<GraphqlPasswordVaultUpdate>, Stop> {
    // Follow the trace of the write that published the hint across Kafka.
    if let Some(origin) = hint.origin {
        tracing::Span::current().add_link(origin);
    }
    // Every hint rechecks the subscriber's admission to the vault.
    match reads.vault_member(actor, team).await {
        Ok(()) => {}
        Err(Error::NotFound | Error::Forbidden) => return Err(Stop::Lost),
        Err(error) => return Err(Stop::Failed(crate::vault_error(error))),
    }
    let targets = Arc::new(GrantTargets::default());
    let mut out = Vec::new();
    match hint.event {
        PasswordVaultTopicEvent::ItemsChanged(metadata) => {
            tracing::Span::current().record("kind", "items");
            for item in metadata.item_ids {
                out.push(item_update(reads, actor, team, ItemId(item), &targets).await?);
            }
        }
        PasswordVaultTopicEvent::FoldersChanged(metadata) => {
            tracing::Span::current().record("kind", "folders");
            let folders = match reads.folders(actor, team).await {
                Ok(folders) => folders,
                Err(Error::NotFound | Error::Forbidden) => return Err(Stop::Lost),
                Err(error) => return Err(Stop::Failed(crate::vault_error(error))),
            };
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
            out.push(item_update(reads, actor, team, item, &targets).await?);
            if let Some(request) = metadata.request_id {
                out.push(request_update(reads, actor, team, item, request).await?);
            }
        }
    }
    tracing::Span::current().record("updates", out.len());
    Ok(out)
}

async fn item_update<Reads: VaultReads>(
    reads: &Reads,
    actor: &Actor,
    team: TeamId,
    item: ItemId,
    targets: &Arc<GrantTargets>,
) -> Result<GraphqlPasswordVaultUpdate, Stop> {
    match reads.vault_item(actor, team, item).await {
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

/// The request as a reviewer of its item sees it now, or a deletion of it for
/// anyone who no longer can (not a manager of the item, or a request no longer
/// current), so no cached copy stays undecided.
async fn request_update<Reads: VaultReads>(
    reads: &Reads,
    actor: &Actor,
    team: TeamId,
    item: ItemId,
    request: Uuid,
) -> Result<GraphqlPasswordVaultUpdate, Stop> {
    let gone = || {
        GraphqlPasswordVaultUpdate::Deletion(GraphqlCacheDeletion::new(
            REQUEST_TYPE,
            ID(request.to_string()),
        ))
    };
    let mut after = None;
    loop {
        let page = reads.item_review_page(actor, team, item, after).await;
        let page = match page {
            Ok(page) => page,
            Err(AgentError::NotFound | AgentError::Forbidden) => return Ok(gone()),
            Err(error) => return Err(Stop::Failed(crate::agent_error(error))),
        };
        if let Some(found) = page
            .requests
            .iter()
            .find(|state| state.request_id == Some(request))
            .and_then(|state| GraphqlPasswordAgentAccessRequest::from_state(team, state))
        {
            return Ok(GraphqlPasswordVaultUpdate::AgentAccessRequest(found));
        }
        match page.next_cursor {
            Some(cursor) => match MacroUserIdStr::parse_from_str(&cursor) {
                Ok(cursor) => after = Some(macro_user_id::cowlike::CowLike::into_owned(cursor)),
                Err(_) => return Ok(gone()),
            },
            None => return Ok(gone()),
        }
    }
}

#[cfg(test)]
mod test;
