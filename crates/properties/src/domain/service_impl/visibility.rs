//! Definition access also governs values attached to a shared entity.

use super::*;
use models_properties::PropertyOwner;

/// Equivalent authenticated principals share one bounded ownership lookup.
pub(super) fn definition_viewer(auth: &EntityAccessAuth) -> (Option<&str>, Option<Uuid>, bool) {
    match auth {
        EntityAccessAuth::Authenticated(user) => (Some(user.as_ref()), None, false),
        EntityAccessAuth::Bot(bot) => match bot.scope() {
            BotReceiptScope::User { acting_user } => (Some(acting_user.as_ref()), None, false),
            BotReceiptScope::Team { team_id } => (None, Some(*team_id), false),
            BotReceiptScope::Channel { .. } => (None, None, false),
        },
        EntityAccessAuth::Internal => (None, None, true),
        EntityAccessAuth::Unauthenticated => (None, None, false),
    }
}

impl<R, P, N, B> PropertiesServiceImpl<R, P, N, B>
where
    R: PropertiesRepo,
    P: PermissionService,
    N: NotificationService,
    B: MacroEventBroker,
    anyhow::Error: From<R::Err>,
{
    /// Resolve ownership once for the definitions in a bounded value read.
    /// Database columns inherit the already-authorized row's access. Internal
    /// maintenance retains access to every definition.
    pub(super) async fn visible_definition_ids(
        &self,
        auth: &EntityAccessAuth,
        definitions: &[(Uuid, &PropertyOwner)],
    ) -> Result<HashSet<Uuid>, PropertiesErr> {
        let user = match auth {
            EntityAccessAuth::Authenticated(user) => Some(user),
            EntityAccessAuth::Bot(bot) => match bot.scope() {
                BotReceiptScope::User { acting_user } => Some(acting_user),
                _ => None,
            },
            _ => None,
        };
        let mut visible = HashSet::new();
        let mut team_definitions = Vec::new();
        for &(id, owner) in definitions {
            let allowed = match (auth, owner) {
                (EntityAccessAuth::Internal, _) => true,
                (_, PropertyOwner::System | PropertyOwner::Database { .. }) => true,
                (_, PropertyOwner::User { user_id }) => {
                    user.is_some_and(|user| user.as_ref() == user_id)
                }
                (EntityAccessAuth::Bot(bot), PropertyOwner::Team { team_id }) => {
                    match bot.scope() {
                        BotReceiptScope::Team { team_id: scope, .. } => scope == team_id,
                        BotReceiptScope::User { .. } => {
                            team_definitions.push(id);
                            false
                        }
                        BotReceiptScope::Channel { .. } => false,
                    }
                }
                (_, PropertyOwner::Team { .. }) => {
                    if user.is_some() {
                        team_definitions.push(id);
                    }
                    false
                }
            };
            if allowed {
                visible.insert(id);
            }
        }
        if let Some(user) = user
            && !team_definitions.is_empty()
        {
            team_definitions.sort_unstable();
            team_definitions.dedup();
            // Full property reads have no definition-count limit. Keep each
            // lookup small enough to use the definition primary-key index.
            for ids in team_definitions.chunks(1_000) {
                visible.extend(
                    self.repository
                        .get_editable_property_definition_ids(ids, user.as_ref())
                        .await
                        .map_err(anyhow::Error::from)?,
                );
            }
        }
        Ok(visible)
    }

    pub(super) async fn require_definition_access(
        &self,
        auth: &EntityAccessAuth,
        definition: &PropertyDefinition,
    ) -> Result<(), PropertiesErr> {
        let visible = self
            .visible_definition_ids(auth, &[(definition.id, &definition.owner)])
            .await?;
        if !visible.contains(&definition.id) {
            return Err(PropertiesErr::NotFound);
        }
        Ok(())
    }

    pub(super) async fn require_definition_id_access(
        &self,
        auth: &EntityAccessAuth,
        id: Uuid,
    ) -> Result<(), PropertiesErr> {
        if matches!(auth, EntityAccessAuth::Internal) || SystemPropertyKey::is_system_uuid(id) {
            return Ok(());
        }
        let definition = self
            .repository
            .get_property_definition(id)
            .await
            .map_err(anyhow::Error::from)?
            .ok_or(PropertiesErr::NotFound)?;
        self.require_definition_access(auth, &definition).await
    }
}
