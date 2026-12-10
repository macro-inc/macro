//! Private-record visibility check for newly added CRM company and contact references.
//!
//! Only newly added UUID references are checked, and only references to a
//! private CRM record (or a contact under a private company) that the actor
//! cannot view are refused. Team-visible records (including archived ones),
//! non-UUID identifiers, missing IDs, and pre-existing references kept on an
//! entity remain allowed as before, including for team- and channel-scoped bots
//! and team members without CRM access.

use std::collections::HashSet;

use entity_access_core::models::EntityAccessAuth;
use macro_event_broker_core::MacroEventBroker;
use properties_types::EntityType;
use properties_types::service::property_value::PropertyValue;
use uuid::Uuid;

use crate::error::PropertiesErr;
use crate::model::{EditReceipt, PropertyAccessReceiptExt};
use crate::ports::{NotificationService, PermissionService, PropertiesRepo};
use crate::service_impl::PropertiesServiceImpl;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum CrmRefKind {
    Company,
    Contact,
}

fn crm_uuid_references(
    value: Option<&PropertyValue>,
    out: &mut Vec<(CrmRefKind, Uuid)>,
    seen: &mut HashSet<(CrmRefKind, Uuid)>,
) {
    let Some(PropertyValue::EntityRef(references)) = value else {
        return;
    };
    for reference in references {
        let kind = match reference.entity_type {
            EntityType::Company => CrmRefKind::Company,
            EntityType::Contact => CrmRefKind::Contact,
            _ => continue,
        };
        let Ok(id) = Uuid::parse_str(&reference.entity_id) else {
            continue;
        };
        let key = (kind, id);
        if seen.insert(key) {
            out.push(key);
        }
    }
}

impl<R, P, N, B> PropertiesServiceImpl<R, P, N, B>
where
    R: PropertiesRepo,
    P: PermissionService,
    N: NotificationService,
    B: MacroEventBroker,
    anyhow::Error: From<R::Err> + From<P::Err> + From<N::Err>,
{
    #[tracing::instrument(
        skip_all,
        fields(entity_id = %access.entity_id(), ?entity_type, %property_definition_id),
        err
    )]
    pub(crate) async fn check_crm_references(
        &self,
        access: &EditReceipt,
        entity_type: EntityType,
        property_definition_id: Uuid,
        value: Option<&PropertyValue>,
    ) -> Result<(), PropertiesErr> {
        let mut next = Vec::new();
        let mut next_set = HashSet::new();
        crm_uuid_references(value, &mut next, &mut next_set);
        if next.is_empty() || matches!(access.auth(), EntityAccessAuth::Internal) {
            return Ok(());
        }
        let previous = self
            .repository
            .get_entity_property_value(access.entity_id(), entity_type, property_definition_id)
            .await
            .map_err(anyhow::Error::from)?;
        let mut previous_vec = Vec::new();
        let mut previous_set = HashSet::new();
        crm_uuid_references(previous.as_ref(), &mut previous_vec, &mut previous_set);

        let mut added_companies = Vec::new();
        let mut added_contacts = Vec::new();
        for (kind, id) in next {
            if previous_set.contains(&(kind, id)) {
                continue;
            }
            match kind {
                CrmRefKind::Company => added_companies.push(id),
                CrmRefKind::Contact => added_contacts.push(id),
            }
        }
        if added_companies.is_empty() && added_contacts.is_empty() {
            return Ok(());
        }

        self.permission_service()?
            .check_crm_reference_visibility(
                access.acting_user_id(),
                &added_companies,
                &added_contacts,
            )
            .await
            .map_err(|err| {
                let anyhow_err = anyhow::Error::from(err);
                match anyhow_err.downcast::<PropertiesErr>() {
                    Ok(prop_err) => prop_err,
                    Err(other) => PropertiesErr::from(other),
                }
            })?;
        Ok(())
    }
}
