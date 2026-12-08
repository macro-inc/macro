//! Current-access adapter for activity reads and realtime recipients.

#[cfg(test)]
mod test;

/// Realtime activity audience: everyone with current access to the entity,
/// so entity timelines (side panels) update live for watchers, not only for
/// the acting subject.
pub struct EntityAccessActivityAudience<S> {
    service: std::sync::Arc<S>,
}

impl<S> EntityAccessActivityAudience<S> {
    /// Compose the audience adapter with primary-backed entity access.
    pub fn new(service: std::sync::Arc<S>) -> Self {
        Self { service }
    }
}

impl<S> activity_core::ports::ActivityAudienceExpander for EntityAccessActivityAudience<S>
where
    S: entity_access_core::ports::EntityAccessService,
{
    type Err = entity_access_core::models::AccessError;

    async fn crm_history_sources(
        &self,
        viewer: &macro_user_id::user_id::MacroUserIdStr<'_>,
        entities: &[(activity_core::models::EntityType, String)],
    ) -> Result<activity_core::ports::EntityActivitySources, Self::Err> {
        Ok(self
            .service
            .visible_crm_history_sources(viewer, entities)
            .await?
            .into_entries()
            .map(|(kind, source, current)| {
                ((kind, source.to_string()), (kind, current.to_string()))
            })
            .collect())
    }

    async fn visible_entities(
        &self,
        viewer: &macro_user_id::user_id::MacroUserIdStr<'_>,
        entities: &[(activity_core::models::EntityType, String)],
    ) -> Result<std::collections::HashSet<(activity_core::models::EntityType, String)>, Self::Err>
    {
        let mut visible = self.service.visible_crm_history(viewer, entities).await?;
        for (kind, id) in entities {
            if !matches!(
                kind,
                activity_core::models::EntityType::CrmCompany
                    | activity_core::models::EntityType::CrmContact
                    | activity_core::models::EntityType::CrmPipeline
            ) && self.viewer_can_see(*kind, id, viewer).await?
            {
                visible.insert((*kind, id.clone()));
            }
        }
        Ok(visible)
    }

    async fn viewer_can_see(
        &self,
        entity_type: activity_core::models::EntityType,
        entity_id: &str,
        viewer: &macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> Result<bool, Self::Err> {
        use entity_access_core::models::{AccessError, ViewAccessLevel};
        match self
            .service
            .generate_entity_access_receipt::<ViewAccessLevel>(viewer, None, entity_id, entity_type)
            .await
        {
            Ok(_) => Ok(true),
            Err(
                AccessError::Unauthorized
                | AccessError::UnauthorizedWithMessage(_)
                | AccessError::NotFound(_)
                | AccessError::BadRequest(_),
            ) => Ok(false),
            Err(error) => Err(error),
        }
    }

    async fn entity_audience(
        &self,
        entity_type: activity_core::models::EntityType,
        entity_id: &str,
    ) -> Result<Vec<macro_user_id::user_id::MacroUserIdStr<'static>>, Self::Err> {
        match self
            .service
            .get_users_by_entity(entity_id, entity_type)
            .await
        {
            // Entity kinds without an expandable audience report BadRequest;
            // deliver those subject-only instead of surfacing an error.
            Err(entity_access_core::models::AccessError::BadRequest(_)) => Ok(Vec::new()),
            result => result,
        }
    }
}
