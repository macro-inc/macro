//! Viewer-scoped vault reads.

use std::sync::Arc;

use async_graphql::{Context, ID};
use passwords::domain::models::{Actor, Error, ItemId, TeamId};
use uuid::Uuid;

use crate::{
    PasswordsGraphqlContext, PasswordsViewer,
    objects::{GrantTargets, GraphqlPasswordItem, GraphqlPasswordVault},
    vault_error,
};

/// The vault's actor and team, when the request may read the vault `id`.
/// Only a person's own session gets a vault, and today a vault id names a
/// team; anything else is no vault.
pub(crate) fn vault_scope(
    ctx: &Context<'_>,
    id: &ID,
) -> async_graphql::Result<Option<(Actor, TeamId)>> {
    let Some(actor) = ctx
        .data_opt::<PasswordsViewer>()
        .and_then(|viewer| viewer.0.clone())
    else {
        return Ok(None);
    };
    let Ok(team) = Uuid::parse_str(id.as_str()) else {
        return Ok(None);
    };
    Ok(Some((actor, TeamId(team))))
}

/// The vault `id` as the viewer sees it; null when Passwords is off for them,
/// they are not a member, or the request is not a person's own session.
#[tracing::instrument(skip_all, err(Debug), name = "passwords.graphql.vault")]
pub async fn resolve_password_vault(
    ctx: &Context<'_>,
    id: ID,
) -> async_graphql::Result<Option<GraphqlPasswordVault>> {
    let Some((actor, team)) = vault_scope(ctx, &id)? else {
        return Ok(None);
    };
    // The folder list is the cheapest read that runs the full admission:
    // rollout, a human account and current membership.
    match ctx
        .data::<PasswordsGraphqlContext>()?
        .vault
        .folders(&actor, team)
        .await
    {
        Ok(_) => Ok(Some(GraphqlPasswordVault {
            team,
            actor,
            targets: Arc::new(GrantTargets::default()),
        })),
        Err(Error::NotFound | Error::Forbidden) => Ok(None),
        Err(error) => Err(vault_error(error)),
    }
}

/// One item as the viewer sees it, or null when gone or hidden.
pub(crate) async fn visible_item(
    services: &PasswordsGraphqlContext,
    actor: &Actor,
    team: TeamId,
    item: ItemId,
    targets: Arc<GrantTargets>,
) -> async_graphql::Result<Option<GraphqlPasswordItem>> {
    match services.vault.vault_item(actor, team, item).await {
        Ok(item) => Ok(Some(GraphqlPasswordItem::new(item, actor.clone(), targets))),
        Err(Error::NotFound | Error::Forbidden) => Ok(None),
        Err(error) => Err(vault_error(error)),
    }
}
