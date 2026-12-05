//! Apply the same definition policy to historical values as to current ones.

use activity::domain::property_visibility::{
    ActivityPropertyVisibility, PropertyVisibilityError, PropertyVisibilityFuture,
};
use model_owner::Owner;
use models_properties::PropertyOwner;
use rootcause::prelude::IntoRootcause;
use tracing::Instrument;

use super::*;

impl<R, P, N, B> ActivityPropertyVisibility for PropertiesServiceImpl<R, P, N, B>
where
    R: PropertiesRepo,
    P: PermissionService,
    N: NotificationService,
    B: MacroEventBroker,
    anyhow::Error: From<R::Err>,
{
    fn visible_properties<'a>(
        &'a self,
        viewer: Option<&'a Owner>,
        property_ids: &'a [Uuid],
    ) -> PropertyVisibilityFuture<'a> {
        Box::pin(
            async move {
                let mut visible = HashSet::new();
                for ids in property_ids.chunks(1_000) {
                    let definitions = self
                        .repository
                        .get_property_definitions(ids)
                        .await
                        .map_err(|error| {
                            PropertyVisibilityError::Internal(
                                anyhow::Error::from(error).into_rootcause(),
                            )
                        })?;
                    if let Some(Owner::User(user)) = viewer {
                        visible.extend(
                            self.visible_definition_ids(
                                &EntityAccessAuth::Authenticated(user.clone()),
                                &definitions
                                    .iter()
                                    .map(|definition| (definition.id, &definition.owner))
                                    .collect::<Vec<_>>(),
                            )
                            .await
                            .map_err(|error| {
                                PropertyVisibilityError::Internal(
                                    rootcause::Report::new(error).into_dynamic(),
                                )
                            })?,
                        );
                    } else {
                        visible.extend(definitions.into_iter().filter_map(|definition| {
                            let allowed = match (&definition.owner, viewer) {
                                (PropertyOwner::System | PropertyOwner::Database { .. }, _) => true,
                                (PropertyOwner::Team { team_id }, Some(Owner::Team(viewer))) => {
                                    team_id == viewer
                                }
                                _ => false,
                            };
                            allowed.then_some(definition.id)
                        }));
                    }
                }
                Ok(visible)
            }
            .instrument(tracing::debug_span!(
                "properties.activity_visibility",
                definition_count = property_ids.len()
            )),
        )
    }
}
