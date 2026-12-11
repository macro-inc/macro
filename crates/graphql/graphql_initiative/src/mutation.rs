//! Initiative mutation fields delegating to the owning domain service.

use std::marker::PhantomData;

use async_graphql::{Context, ID, Object};
use graphql_common::{parse_id, require_authenticated_user};
use graphql_soup::{GraphqlSoupInitiative, SoupEntityEdges, SoupItemDataLoader};

use crate::{
    InitiativeGraphqlContext, graphql_error,
    inputs::{CreateInitiativeInput, UpdateInitiativeInput},
    query::load_from_soup,
};

/// Primary-backed canonical Soup reader for initiative detail and mutation replies.
/// List queries and subscriptions retain their replica-backed Soup reader.
#[derive(Clone)]
pub struct InitiativeEntityLoader(pub SoupItemDataLoader);

/// Root initiative mutations composed into the complete schema.
pub struct InitiativeMutationRoot<E: SoupEntityEdges>(PhantomData<E>);

impl<E: SoupEntityEdges> Default for InitiativeMutationRoot<E> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

/// Authenticated initiative lifecycle and sharing mutations. Tasks join a project through
/// their Project property.
#[Object]
impl<E: SoupEntityEdges> InitiativeMutationRoot<E> {
    /// Create an initiative owned by the authenticated user.
    async fn create_initiative(
        &self,
        ctx: &Context<'_>,
        input: CreateInitiativeInput,
    ) -> async_graphql::Result<GraphqlSoupInitiative<E>> {
        let user = require_authenticated_user(ctx)?;
        let detail = ctx
            .data::<InitiativeGraphqlContext>()?
            .0
            .create(user.clone(), input.try_into()?)
            .await
            .map_err(graphql_error)?;
        load_from_soup(
            &ctx.data::<InitiativeEntityLoader>()?.0,
            user,
            detail.id.as_uuid(),
        )
        .await?
        .ok_or_else(|| graphql_error(project_core::models::InitiativeError::NotFound))
    }

    /// Update project fields; owner-only sharing and membership policy remains in the domain.
    async fn update_initiative(
        &self,
        ctx: &Context<'_>,
        initiative_id: ID,
        input: UpdateInitiativeInput,
    ) -> async_graphql::Result<GraphqlSoupInitiative<E>> {
        let user = require_authenticated_user(ctx)?;
        let id = parse_id(initiative_id, "initiativeId")?;
        let request: project_core::models::UpdateInitiativeRequest = input.try_into()?;
        // A public link outlasts an account manager's access and reaches
        // anybody.
        if request
            .share_permission
            .as_ref()
            .is_some_and(|share| share.opens_public_link())
        {
            refuse_account_manager(ctx)?;
        }
        let detail = ctx
            .data::<InitiativeGraphqlContext>()?
            .0
            .update(user.clone(), id, request)
            .await
            .map_err(graphql_error)?;
        load_from_soup(
            &ctx.data::<InitiativeEntityLoader>()?.0,
            user,
            detail.id.as_uuid(),
        )
        .await?
        .ok_or_else(|| graphql_error(project_core::models::InitiativeError::NotFound))
    }

    /// Idempotently ensure the collaborative description surface of an initiative the viewer
    /// can see, returning its id, which is the initiative's id. Call before connecting.
    async fn ensure_initiative_description_surface(
        &self,
        ctx: &Context<'_>,
        initiative_id: ID,
    ) -> async_graphql::Result<ID> {
        let user = require_authenticated_user(ctx)?;
        let id = parse_id(initiative_id, "initiativeId")?;
        ctx.data::<InitiativeGraphqlContext>()?
            .0
            .ensure_description_surface(user, id)
            .await
            .map_err(graphql_error)?;
        Ok(ID(id.to_string()))
    }

    /// Idempotently ensure a backing Drive folder exists for an initiative the viewer
    /// can see, returning its folder id.
    async fn ensure_initiative_folder(
        &self,
        ctx: &Context<'_>,
        initiative_id: ID,
    ) -> async_graphql::Result<ID> {
        let user = require_authenticated_user(ctx)?;
        let id = parse_id(initiative_id, "initiativeId")?;
        let folder_id = ctx
            .data::<InitiativeGraphqlContext>()?
            .0
            .ensure_folder(user, id)
            .await
            .map_err(graphql_error)?;
        Ok(ID(folder_id.to_string()))
    }

    /// Delete an initiative after its owner capability has been verified. The
    /// delete purges it, so an account manager may not.
    async fn delete_initiative(
        &self,
        ctx: &Context<'_>,
        initiative_id: ID,
    ) -> async_graphql::Result<bool> {
        let user = require_authenticated_user(ctx)?;
        refuse_account_manager(ctx)?;
        let id = parse_id(initiative_id, "initiativeId")?;
        ctx.data::<InitiativeGraphqlContext>()?
            .0
            .delete(user, id)
            .await
            .map_err(graphql_error)?;
        Ok(true)
    }
}

/// Refuses the request when an account manager's credential sent it, as the
/// mounting adapter records on the entity mutation actor.
fn refuse_account_manager(ctx: &Context<'_>) -> async_graphql::Result<()> {
    if ctx
        .data_opt::<entity_mutation_core::EntityMutationActor>()
        .is_some_and(|actor| actor.account_manager)
    {
        return Err(async_graphql::Error::new(
            "An account manager cannot do this for the account: it would outlast the manager's access or can't be undone. Ask the account holder to do it.",
        ));
    }
    Ok(())
}
