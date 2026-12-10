use chrono::NaiveDate;
use macro_rpc::convert::{ConversionError, enumeration, invalid};
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use uuid::Uuid;

use crate::generated as proto;
use crate::{OwnedEntityKind, OwnedEntityPurge, StarterGuide};

pub(crate) mod filters;
pub(crate) mod properties;
pub(crate) mod search;

pub(crate) fn macro_user(
    user: Option<proto::MacroUser>,
    field: &'static str,
) -> Result<MacroUserIdStr<'static>, ConversionError> {
    let user = macro_rpc::convert::required(user, field)?;
    MacroUserIdStr::parse_from_str(&user.id)
        .map(CowLike::into_owned)
        .map_err(|_| invalid(field, "expected a Macro user ID"))
}

pub(crate) fn uuid(value: &str, field: &'static str) -> Result<Uuid, ConversionError> {
    Uuid::parse_str(value).map_err(|_| invalid(field, "expected a UUID"))
}

pub(crate) fn optional_uuid(
    value: Option<String>,
    field: &'static str,
) -> Result<Option<Uuid>, ConversionError> {
    value.as_deref().map(|raw| uuid(raw, field)).transpose()
}

pub(crate) fn naive_date(value: &str, field: &'static str) -> Result<NaiveDate, ConversionError> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|_| invalid(field, "expected an ISO-8601 date (YYYY-MM-DD)"))
}

impl From<&MacroUserIdStr<'_>> for proto::MacroUser {
    fn from(user: &MacroUserIdStr<'_>) -> Self {
        Self {
            id: user.to_string(),
        }
    }
}

impl From<OwnedEntityPurge> for proto::PurgeOwnedEntityRequest {
    fn from(request: OwnedEntityPurge) -> Self {
        let kind = match request.kind {
            OwnedEntityKind::Document => proto::OwnedEntityKind::Document,
            OwnedEntityKind::Chat => proto::OwnedEntityKind::Chat,
            OwnedEntityKind::Project => proto::OwnedEntityKind::Project,
        };
        Self {
            kind: kind.into(),
            entity_id: request.entity_id.to_string(),
            owner_principal: request.owner.principal_id(),
        }
    }
}

impl TryFrom<proto::PurgeOwnedEntityRequest> for OwnedEntityPurge {
    type Error = ConversionError;

    fn try_from(request: proto::PurgeOwnedEntityRequest) -> Result<Self, Self::Error> {
        let kind = enumeration(request.kind, "kind", |kind| match kind {
            proto::OwnedEntityKind::Unspecified => None,
            proto::OwnedEntityKind::Document => Some(OwnedEntityKind::Document),
            proto::OwnedEntityKind::Chat => Some(OwnedEntityKind::Chat),
            proto::OwnedEntityKind::Project => Some(OwnedEntityKind::Project),
        })?;
        Ok(Self {
            kind,
            entity_id: uuid(&request.entity_id, "entity_id")?,
            owner: Owner::from_principal_str(&request.owner_principal)
                .map_err(|_| invalid("owner_principal", "expected an owner principal"))?,
        })
    }
}

impl From<StarterGuide> for proto::StarterGuide {
    fn from(guide: StarterGuide) -> Self {
        Self {
            document_id: guide.document_id.to_string(),
            document_name: guide.document_name,
        }
    }
}

impl TryFrom<proto::StarterGuide> for StarterGuide {
    type Error = ConversionError;

    fn try_from(guide: proto::StarterGuide) -> Result<Self, Self::Error> {
        Ok(Self {
            document_id: uuid(&guide.document_id, "document_id")?,
            document_name: guide.document_name,
        })
    }
}
