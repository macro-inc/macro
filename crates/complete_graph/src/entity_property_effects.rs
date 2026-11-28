use std::{collections::HashSet, marker::PhantomData};

use async_graphql::{Context, Object};
use graphql_common::require_authenticated_user;
use graphql_properties::{
    EntityPropertyOptionDelta, EntityPropertyWriter, UpdateEntityPropertyOptionsInput,
};
use graphql_soup::{PrimarySoupItemLoader, SoupEntityEdges, SoupPatch};
use model_entity::{Entity, EntityType};
use uuid::Uuid;

/// The composer batch bound preserved from the REST option endpoint.
const MAX_TAG_PROPERTIES: usize = 100;
/// The shared bound for additions and removals on one property in a batch.
const MAX_OPTION_IDS_PER_PROPERTY: usize = 500;

/// Check batch size and uniqueness before looking up access or assignments.
fn validate_option_batch(updates: &[EntityPropertyOptionDelta]) -> async_graphql::Result<()> {
    if updates.len() > MAX_TAG_PROPERTIES {
        return Err(async_graphql::Error::new(format!(
            "Cannot update more than {MAX_TAG_PROPERTIES} properties at once"
        )));
    }
    let mut definitions = HashSet::with_capacity(updates.len());
    for update in updates {
        if !definitions.insert(update.property_definition_id) {
            return Err(async_graphql::Error::new(
                "Duplicate property id in request",
            ));
        }
        if update.add_option_ids.len() + update.remove_option_ids.len()
            > MAX_OPTION_IDS_PER_PROPERTY
        {
            return Err(async_graphql::Error::new(format!(
                "Cannot change more than {MAX_OPTION_IDS_PER_PROPERTY} options for a property at once"
            )));
        }
    }
    Ok(())
}

/// Property option updates that also return the parent Soup entity.
pub(crate) struct EntityPropertyEffectsRoot<W, E>(PhantomData<fn() -> (W, E)>);

impl<W, E> Default for EntityPropertyEffectsRoot<W, E> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

/// A committed option update and the entity whose assignments changed.
struct EntityPropertyOptionEffects<E> {
    /// Resolve using the authenticated viewer after the option transaction commits.
    entity: Entity<'static>,
    /// The composed Soup edges for this schema.
    edges: PhantomData<fn() -> E>,
}

/// The parent entity after its property options have been committed.
#[Object]
impl<E: SoupEntityEdges> EntityPropertyOptionEffects<E> {
    /// The current entity, including the committed option assignments.
    async fn effect(&self, ctx: &Context<'_>) -> async_graphql::Result<Option<SoupPatch<E>>> {
        let effect = SoupPatch::hydrate_updated(
            require_authenticated_user(ctx)?,
            self.entity.clone(),
            ctx.data_opt::<PrimarySoupItemLoader>()
                .map(PrimarySoupItemLoader::loader),
        )
        .await;

        let error = match effect {
            Ok(Some(effect)) => return Ok(Some(effect)),
            Ok(None) => async_graphql::Error::new("Committed entity is unavailable"),
            Err(error) => error,
        };
        // Preserve the committed outcome and report the missing row at its field path.
        ctx.add_error(ctx.set_error_path(error.into_server_error(ctx.item.pos)));
        Ok(None)
    }
}

#[Object]
impl<W: EntityPropertyWriter, E: SoupEntityEdges> EntityPropertyEffectsRoot<W, E> {
    /// Apply option deltas and return the document or folder for normalized readers.
    #[tracing::instrument(skip_all, err(Debug), fields(entity_id = tracing::field::Empty))]
    async fn update_soup_entity_property_options(
        &self,
        ctx: &Context<'_>,
        input: UpdateEntityPropertyOptionsInput,
    ) -> async_graphql::Result<EntityPropertyOptionEffects<E>> {
        require_authenticated_user(ctx)?;
        let (entity, updates) = input.into_model()?;
        validate_option_batch(&updates)?;
        if !matches!(
            entity.entity_type,
            EntityType::Document | EntityType::Project
        ) {
            return Err(async_graphql::Error::new(
                "only documents and folders are supported",
            ));
        }
        let id = Uuid::parse_str(&entity.entity_id)
            .map_err(|_| async_graphql::Error::new("entityId must be a UUID"))?;
        tracing::Span::current().record("entity_id", tracing::field::display(id));

        ctx.data::<W>()?
            .apply_entity_property_options(entity.clone(), updates)
            .await
            .map_err(|error| async_graphql::Error::new(error.to_string()))?;
        Ok(EntityPropertyOptionEffects {
            entity,
            edges: PhantomData,
        })
    }
}
