use super::CrmHttpError;
use axum::{
    Json,
    extract::{Path, State},
};
use macro_authorization_core::ports::MacroAuthorizationService;
use model_error_response::ErrorResponse;
use serde::Serialize;
use utoipa::ToSchema;
use uuid::Uuid;
use {entity_access_core::models::ViewAccessLevel, entity_access_core::ports::EntityAccessService};

use crate::axum_extractors::CrmContactAccessLevelExtractor;
use crm_core::{model::SharedAddressContact, service::CrmService};

use super::CrmRouterState;

/// A person who holds one of another person's addresses.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ContactSharingAddressResponse {
    /// The person.
    pub id: Uuid,
    /// Their name, when they have one.
    pub name: Option<String>,
    /// Their primary address.
    pub email: Option<String>,
    /// The company they are filed under, if any.
    pub company_id: Option<Uuid>,
    /// That company's name as listings show it.
    pub company_name: Option<String>,
    /// The addresses they hold that the person asked about holds too.
    pub shared_addresses: Vec<String>,
}

impl From<SharedAddressContact> for ContactSharingAddressResponse {
    fn from(contact: SharedAddressContact) -> Self {
        Self {
            id: contact.id,
            name: contact.name,
            email: contact.email,
            company_id: contact.company_id,
            company_name: contact.company_name,
            shared_addresses: contact.shared_addresses,
        }
    }
}

/// Response from listing the people who share a person's addresses.
#[derive(Debug, Serialize, ToSchema)]
pub struct ContactsSharingAddressesResponse {
    /// The people, most recently interacted first.
    pub contacts: Vec<ContactSharingAddressResponse>,
}

/// List the caller's team's other people who hold one of this person's
/// addresses, primary or further, that the caller may see: at most 50, most
/// recently interacted first, archived people and people under archived
/// companies left out. The team's people listings show one person per
/// primary address, so a merge of people who share one starts from these.
/// Access to the person is enforced by [`CrmContactAccessLevelExtractor`].
#[utoipa::path(
    get,
    path = "/crm/contacts/{contact_id}/same-address",
    operation_id = "list_contacts_sharing_addresses",
    params(
        ("contact_id" = Uuid, Path, description = "The CRM contact whose addresses to match"),
    ),
    responses(
        (status = 200, body = ContactsSharingAddressesResponse),
        (status = 401, body = ErrorResponse),
        (status = 404, body = ErrorResponse),
        (status = 500, body = ErrorResponse),
    ),
)]
#[tracing::instrument(skip_all, err, fields(contact_id = %contact_id))]
pub async fn handler<
    C: CrmService,
    St,
    Eas: EntityAccessService,
    Auth: MacroAuthorizationService,
>(
    access: CrmContactAccessLevelExtractor<ViewAccessLevel, Eas, Auth>,
    State(state): State<CrmRouterState<C, St, Eas, Auth>>,
    Path(contact_id): Path<Uuid>,
) -> Result<Json<ContactsSharingAddressesResponse>, CrmHttpError> {
    let contacts = state
        .service
        .list_contacts_sharing_addresses(&access.receipt)
        .await?
        .into_iter()
        .map(Into::into)
        .collect();

    Ok(Json(ContactsSharingAddressesResponse { contacts }))
}
