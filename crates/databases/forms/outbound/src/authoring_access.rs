//! Receipt acquisition through the owning entity-access service.
use databases_core::models::Viewer;
use forms_core::authoring::{AuthoringError, Code, ports::AuthoringAccess};
use std::sync::Arc;
use {
    entity_access_core::models::BotAccessScope, entity_access_core::models::Entity,
    entity_access_core::models::EntityAccessReceipt,
    entity_access_core::models::RequiredPermission, entity_access_core::ports::EntityAccessService,
};

/// Delegates user and bot-on-behalf checks to the shared authorization boundary.
pub struct EntityAuthoringAccess<Access>(pub Arc<Access>);
impl<A: EntityAccessService> AuthoringAccess for EntityAuthoringAccess<A> {
    async fn receipt<L: RequiredPermission>(
        &self,
        actor: &Viewer,
        entity: Entity,
    ) -> Result<EntityAccessReceipt<L>, AuthoringError> {
        let receipt = match actor.acting_bot {
            Some(bot) => {
                self.0
                    .generate_bot_entity_access_receipt::<L>(
                        bot,
                        BotAccessScope::user(actor.user_id.clone()),
                        &entity.entity_id,
                        entity.entity_type,
                    )
                    .await
            }
            None => {
                self.0
                    .generate_entity_access_receipt::<L>(
                        &actor.user_id,
                        None,
                        &entity.entity_id,
                        entity.entity_type,
                    )
                    .await
            }
        };
        receipt.map_err(|_| {
            AuthoringError::new(
                Code::Forbidden,
                "entity",
                "This actor does not have the required access to the selected form or database.",
            )
        })
    }
}
