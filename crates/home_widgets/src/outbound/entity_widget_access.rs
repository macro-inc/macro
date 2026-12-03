//! Which items a person can open, through entity access.

use std::collections::HashSet;

use entity_access::domain::models::AccessError;
use entity_access::domain::ports::EntityAccessService;
use macro_user_id::user_id::MacroUserIdStr;

use crate::domain::error::HomeWidgetError;
use crate::domain::models::WidgetItem;
use crate::domain::ports::WidgetAccess;

/// [`WidgetAccess`] over entity access: one batch for documents, and
/// databases item by item, as `get_entity_permissions` answers them.
pub struct EntityWidgetAccess<Svc> {
    access: Svc,
}

impl<Svc> EntityWidgetAccess<Svc> {
    /// Access as `access` answers it.
    pub fn new(access: Svc) -> Self {
        Self { access }
    }
}

impl<Svc> WidgetAccess for EntityWidgetAccess<Svc>
where
    Svc: EntityAccessService,
{
    async fn openable(
        &self,
        user: &MacroUserIdStr<'static>,
        org_id: Option<i64>,
        items: &[WidgetItem],
    ) -> Result<HashSet<WidgetItem>, HomeWidgetError> {
        let entities = items
            .iter()
            .map(|item| item.entity_type().with_entity_string(item.id()))
            .collect::<Vec<_>>();
        let permissions = self
            .access
            .get_entity_permissions(&user.0, org_id, &entities)
            .await;

        // An item the person can't open, or that is gone, answers a refusal
        // and is left out; a check that failed fails the list, so no widget
        // seems to have lost its access when it hasn't.
        let mut openable = HashSet::new();
        for (item, permission) in items.iter().zip(permissions) {
            match permission {
                Ok(_) => {
                    openable.insert(item.clone());
                }
                Err(
                    AccessError::Unauthorized
                    | AccessError::UnauthorizedWithMessage(_)
                    | AccessError::NotFound(_)
                    | AccessError::BadRequest(_),
                ) => {}
                Err(AccessError::Unavailable(report) | AccessError::Internal(report)) => {
                    return Err(HomeWidgetError::Internal(report));
                }
            }
        }
        Ok(openable)
    }
}
