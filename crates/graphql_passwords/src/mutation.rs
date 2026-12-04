//! Metadata-only vault mutations. Each returns what it changed, with ids, so
//! the normalized cache updates every view; a deletion returns
//! `GraphqlCacheDeletion` markers. Values never pass through here.

use std::sync::Arc;

use async_graphql::{Context, ID, Object};
use graphql_common::GraphqlCacheDeletion;
use macro_user_id::user_id::MacroUserIdStr;
use passwords::domain::{
    agent::{ResolveRequest, RevokeBody, RevokeScope},
    models::{Actor, Grant, GranteeKind, ItemId, TeamId},
};
use uuid::Uuid;

use crate::{
    PasswordsGraphqlContext, agent_error, bad_input,
    inputs::{
        GraphqlPasswordAgentRequestDecision, GraphqlPasswordAgentRevokeScope, PasswordGrantInput,
    },
    objects::{
        GrantTargets, GraphqlPasswordFolder, GraphqlPasswordGranteeKind, GraphqlPasswordItem,
    },
    query::{vault_scope, visible_item},
    vault_error,
};

/// Cache typenames for deletion markers, shared with the subscription.
pub(crate) const ITEM_TYPE: &str = "PasswordItem";
pub(crate) const FOLDER_TYPE: &str = "PasswordFolder";

/// Vault mutations, merged into the complete schema's mutation root.
#[derive(Default)]
pub struct PasswordsMutationRoot;

fn scope(ctx: &Context<'_>, vault_id: &ID) -> async_graphql::Result<(Actor, TeamId)> {
    let (actor, team) = vault_scope(ctx, vault_id)?
        .ok_or_else(|| crate::coded("vault not found", "NOT_FOUND", false))?;
    tracing::Span::current().record("vault_id", tracing::field::display(team.0));
    Ok((actor, team))
}

/// Record an opaque id the span is searched by.
fn record_id(field: &'static str, id: Uuid) {
    tracing::Span::current().record(field, tracing::field::display(id));
}

fn uuid(id: &ID, what: &str) -> async_graphql::Result<Uuid> {
    Uuid::parse_str(id.as_str()).map_err(|_| bad_input(format!("{what} is not an id")))
}

/// An item after a change: as the viewer now sees it, or a deletion when the
/// change ended their own access (unsharing it from themselves).
#[derive(async_graphql::Union)]
#[graphql(name = "PasswordItemChange")]
pub enum GraphqlPasswordItemChange {
    /// The item as the viewer now sees it.
    Item(GraphqlPasswordItem),
    /// The viewer can no longer see the item.
    Deletion(GraphqlCacheDeletion),
}

/// The item after a committed change. A read-back failure is never reported
/// as retryable: the change is saved, and retrying it would conflict.
async fn item_after(
    services: &PasswordsGraphqlContext,
    actor: &Actor,
    team: TeamId,
    item: ItemId,
) -> async_graphql::Result<GraphqlPasswordItemChange> {
    match visible_item(
        services,
        actor,
        team,
        item,
        Arc::new(GrantTargets::default()),
    )
    .await
    {
        Ok(Some(found)) => Ok(GraphqlPasswordItemChange::Item(found)),
        Ok(None) => Ok(GraphqlPasswordItemChange::Deletion(
            GraphqlCacheDeletion::new(ITEM_TYPE, ID(item.0.to_string())),
        )),
        Err(error) => {
            tracing::error!(error = ?error.message, item_id = %item.0, "passwords read after write failed");
            Err(crate::coded(
                "the change was saved but could not be read back; read the vault again",
                "READ_AFTER_WRITE_FAILED",
                false,
            ))
        }
    }
}

/// Vault mutations, merged into the complete schema's mutation root.
#[Object]
impl PasswordsMutationRoot {
    /// Star or unstar an item for the viewer only.
    #[tracing::instrument(skip_all, err(Debug), name = "passwords.graphql.set_favorite", fields(vault_id = tracing::field::Empty, item_id = tracing::field::Empty, folder_id = tracing::field::Empty))]
    async fn set_password_item_favorite(
        &self,
        ctx: &Context<'_>,
        vault_id: ID,
        item_id: ID,
        favorite: bool,
    ) -> async_graphql::Result<GraphqlPasswordItemChange> {
        let (actor, team) = scope(ctx, &vault_id)?;
        let item = ItemId(uuid(&item_id, "itemId")?);
        record_id("item_id", item.0);
        let services = ctx.data::<PasswordsGraphqlContext>()?;
        services
            .vault
            .set_favorite(&actor, team, item, favorite)
            .await
            .map_err(vault_error)?;
        item_after(services, &actor, team, item).await
    }

    /// File an item in a folder, or at the top level with a null folder.
    #[tracing::instrument(skip_all, err(Debug), name = "passwords.graphql.move_item", fields(vault_id = tracing::field::Empty, item_id = tracing::field::Empty, folder_id = tracing::field::Empty))]
    async fn move_password_item(
        &self,
        ctx: &Context<'_>,
        vault_id: ID,
        item_id: ID,
        folder_id: Option<ID>,
        expected_version: i32,
    ) -> async_graphql::Result<GraphqlPasswordItemChange> {
        let (actor, team) = scope(ctx, &vault_id)?;
        let item = ItemId(uuid(&item_id, "itemId")?);
        record_id("item_id", item.0);
        let folder = folder_id
            .map(|folder| uuid(&folder, "folderId"))
            .transpose()?;
        let services = ctx.data::<PasswordsGraphqlContext>()?;
        services
            .vault
            .move_item(&actor, team, item, folder, expected_version)
            .await
            .map_err(vault_error)?;
        item_after(services, &actor, team, item).await
    }

    /// Replace an item's human grants: the people and team it is shared with.
    #[tracing::instrument(skip_all, err(Debug), name = "passwords.graphql.share_item", fields(vault_id = tracing::field::Empty, item_id = tracing::field::Empty, folder_id = tracing::field::Empty))]
    async fn share_password_item(
        &self,
        ctx: &Context<'_>,
        vault_id: ID,
        item_id: ID,
        grants: Vec<PasswordGrantInput>,
    ) -> async_graphql::Result<GraphqlPasswordItemChange> {
        let (actor, team) = scope(ctx, &vault_id)?;
        let item = ItemId(uuid(&item_id, "itemId")?);
        record_id("item_id", item.0);
        let services = ctx.data::<PasswordsGraphqlContext>()?;
        let grants = grants
            .into_iter()
            .map(|grant| Grant {
                kind: match grant.kind {
                    GraphqlPasswordGranteeKind::User => GranteeKind::User,
                    GraphqlPasswordGranteeKind::Team => GranteeKind::Team,
                },
                id: grant.grantee_id.to_string(),
                permission: grant.permission.into(),
            })
            .collect();
        services
            .vault
            .share(&actor, team, item, grants)
            .await
            .map_err(vault_error)?;
        item_after(services, &actor, team, item).await
    }

    /// Delete an item and its values.
    #[tracing::instrument(skip_all, err(Debug), name = "passwords.graphql.delete_item", fields(vault_id = tracing::field::Empty, item_id = tracing::field::Empty, folder_id = tracing::field::Empty))]
    async fn delete_password_item(
        &self,
        ctx: &Context<'_>,
        vault_id: ID,
        item_id: ID,
    ) -> async_graphql::Result<GraphqlCacheDeletion> {
        let (actor, team) = scope(ctx, &vault_id)?;
        let item = ItemId(uuid(&item_id, "itemId")?);
        record_id("item_id", item.0);
        ctx.data::<PasswordsGraphqlContext>()?
            .vault
            .delete(&actor, team, item)
            .await
            .map_err(vault_error)?;
        Ok(GraphqlCacheDeletion::new(ITEM_TYPE, ID(item.0.to_string())))
    }

    /// Unpin where agents may send an item's value.
    #[tracing::instrument(skip_all, err(Debug), name = "passwords.graphql.clear_credential_use", fields(vault_id = tracing::field::Empty, item_id = tracing::field::Empty, folder_id = tracing::field::Empty))]
    async fn clear_password_item_credential_use(
        &self,
        ctx: &Context<'_>,
        vault_id: ID,
        item_id: ID,
    ) -> async_graphql::Result<GraphqlPasswordItemChange> {
        let (actor, team) = scope(ctx, &vault_id)?;
        let item = ItemId(uuid(&item_id, "itemId")?);
        record_id("item_id", item.0);
        let services = ctx.data::<PasswordsGraphqlContext>()?;
        services
            .vault
            .clear_credential_use(&actor, team, item)
            .await
            .map_err(vault_error)?;
        item_after(services, &actor, team, item).await
    }

    /// Create a folder with a client-minted UUIDv7 id; resending the same id
    /// returns the folder already there.
    #[tracing::instrument(skip_all, err(Debug), name = "passwords.graphql.create_folder", fields(vault_id = tracing::field::Empty, item_id = tracing::field::Empty, folder_id = tracing::field::Empty))]
    async fn create_password_folder(
        &self,
        ctx: &Context<'_>,
        vault_id: ID,
        id: ID,
        name: String,
        parent_id: Option<ID>,
    ) -> async_graphql::Result<GraphqlPasswordFolder> {
        let (actor, team) = scope(ctx, &vault_id)?;
        let id = uuid(&id, "id")?;
        record_id("folder_id", id);
        let parent = parent_id
            .map(|parent| uuid(&parent, "parentId"))
            .transpose()?;
        ctx.data::<PasswordsGraphqlContext>()?
            .vault
            .create_folder(&actor, team, Some(id), name, parent)
            .await
            .map(GraphqlPasswordFolder)
            .map_err(vault_error)
    }

    /// Rename a folder.
    #[tracing::instrument(skip_all, err(Debug), name = "passwords.graphql.rename_folder", fields(vault_id = tracing::field::Empty, item_id = tracing::field::Empty, folder_id = tracing::field::Empty))]
    async fn rename_password_folder(
        &self,
        ctx: &Context<'_>,
        vault_id: ID,
        folder_id: ID,
        name: String,
    ) -> async_graphql::Result<GraphqlPasswordFolder> {
        let (actor, team) = scope(ctx, &vault_id)?;
        let folder = uuid(&folder_id, "folderId")?;
        record_id("folder_id", folder);
        ctx.data::<PasswordsGraphqlContext>()?
            .vault
            .rename_folder(&actor, team, folder, name)
            .await
            .map(GraphqlPasswordFolder)
            .map_err(vault_error)
    }

    /// Move a folder under another, or to the top level with a null parent.
    #[tracing::instrument(skip_all, err(Debug), name = "passwords.graphql.move_folder", fields(vault_id = tracing::field::Empty, item_id = tracing::field::Empty, folder_id = tracing::field::Empty))]
    async fn move_password_folder(
        &self,
        ctx: &Context<'_>,
        vault_id: ID,
        folder_id: ID,
        parent_id: Option<ID>,
    ) -> async_graphql::Result<GraphqlPasswordFolder> {
        let (actor, team) = scope(ctx, &vault_id)?;
        let folder = uuid(&folder_id, "folderId")?;
        record_id("folder_id", folder);
        let parent = parent_id
            .map(|parent| uuid(&parent, "parentId"))
            .transpose()?;
        ctx.data::<PasswordsGraphqlContext>()?
            .vault
            .move_folder(&actor, team, folder, parent)
            .await
            .map(GraphqlPasswordFolder)
            .map_err(vault_error)
    }

    /// Delete a folder and every folder under it; their items move to the
    /// top level. Returns a deletion for each folder and the unfiled item ids.
    #[tracing::instrument(skip_all, err(Debug), name = "passwords.graphql.delete_folder", fields(vault_id = tracing::field::Empty, item_id = tracing::field::Empty, folder_id = tracing::field::Empty))]
    async fn delete_password_folder(
        &self,
        ctx: &Context<'_>,
        vault_id: ID,
        folder_id: ID,
    ) -> async_graphql::Result<PasswordFolderDeletion> {
        let (actor, team) = scope(ctx, &vault_id)?;
        let folder = uuid(&folder_id, "folderId")?;
        record_id("folder_id", folder);
        let services = ctx.data::<PasswordsGraphqlContext>()?;
        let deletion = services
            .vault
            .delete_folder(&actor, team, folder)
            .await
            .map_err(vault_error)?;
        Ok(PasswordFolderDeletion {
            folders: deletion
                .folders
                .into_iter()
                .map(|folder| GraphqlCacheDeletion::new(FOLDER_TYPE, ID(folder.to_string())))
                .collect(),
            unfiled_item_ids: deletion
                .items
                .into_iter()
                .map(|item| ID(item.0.to_string()))
                .collect(),
        })
    }

    /// Approve or deny an agent's request for an item.
    #[tracing::instrument(skip_all, err(Debug), name = "passwords.graphql.resolve_agent_request", fields(vault_id = tracing::field::Empty, item_id = tracing::field::Empty, folder_id = tracing::field::Empty))]
    async fn resolve_password_agent_access_request(
        &self,
        ctx: &Context<'_>,
        vault_id: ID,
        item_id: ID,
        request_id: ID,
        decision: GraphqlPasswordAgentRequestDecision,
        expected_revision: i64,
    ) -> async_graphql::Result<GraphqlPasswordItemChange> {
        let (actor, team) = scope(ctx, &vault_id)?;
        let item = ItemId(uuid(&item_id, "itemId")?);
        record_id("item_id", item.0);
        let request = uuid(&request_id, "requestId")?;
        let body = match decision {
            GraphqlPasswordAgentRequestDecision::View => ResolveRequest::Approve {
                revision: expected_revision,
                permission: passwords::domain::models::Permission::View,
            },
            GraphqlPasswordAgentRequestDecision::Edit => ResolveRequest::Approve {
                revision: expected_revision,
                permission: passwords::domain::models::Permission::Edit,
            },
            GraphqlPasswordAgentRequestDecision::Deny => ResolveRequest::Deny {
                revision: expected_revision,
            },
        };
        let services = ctx.data::<PasswordsGraphqlContext>()?;
        services
            .agents
            .resolve(&actor, team, item, request, Ok(body))
            .await
            .map_err(agent_error)?;
        item_after(services, &actor, team, item).await
    }

    /// Take back an agent's standing approval, or its grant too.
    #[tracing::instrument(skip_all, err(Debug), name = "passwords.graphql.revoke_agent_access", fields(vault_id = tracing::field::Empty, item_id = tracing::field::Empty, folder_id = tracing::field::Empty))]
    async fn revoke_password_agent_access(
        &self,
        ctx: &Context<'_>,
        vault_id: ID,
        item_id: ID,
        agent_account_id: ID,
        scope: GraphqlPasswordAgentRevokeScope,
        expected_permission_revision: i64,
    ) -> async_graphql::Result<GraphqlPasswordItemChange> {
        let (actor, team) = self::scope(ctx, &vault_id)?;
        let item = ItemId(uuid(&item_id, "itemId")?);
        record_id("item_id", item.0);
        let agent = MacroUserIdStr::parse_from_str(agent_account_id.as_str())
            .map(macro_user_id::cowlike::CowLike::into_owned)
            .map_err(|_| bad_input("agentAccountId is not an account id"))?;
        let services = ctx.data::<PasswordsGraphqlContext>()?;
        services
            .agents
            .revoke(
                &actor,
                team,
                item,
                Ok(agent),
                Ok(RevokeBody {
                    expected_permission_revision,
                    scope: match scope {
                        GraphqlPasswordAgentRevokeScope::Approval => RevokeScope::Approval,
                        GraphqlPasswordAgentRevokeScope::GrantAndApproval => {
                            RevokeScope::GrantAndApproval
                        }
                    },
                }),
            )
            .await
            .map_err(agent_error)?;
        item_after(services, &actor, team, item).await
    }
}

/// What deleting a folder removed and moved.
#[derive(async_graphql::SimpleObject)]
pub struct PasswordFolderDeletion {
    /// One deletion per removed folder.
    pub folders: Vec<GraphqlCacheDeletion>,
    /// Items the deletion unfiled when it committed. Ids only: read the items
    /// again for their current folder, since a later move may have filed them.
    pub unfiled_item_ids: Vec<ID>,
}
