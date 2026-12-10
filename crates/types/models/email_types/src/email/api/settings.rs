use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::email::service::settings::AliasSignature;

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Settings {
    pub signature_on_replies_forwards: Option<bool>,
    /// The user's email signature content (HTML). On a patch, omit or send
    /// `null` to leave unchanged (both deserialize to `None`); pass an empty
    /// string to clear it. The column cannot be set to SQL NULL via patch.
    pub signature: Option<String>,
    /// Whether messages sent from this inbox carry an open-tracking pixel.
    pub read_receipts_enabled: Option<bool>,
    /// Signatures of the inbox's send-as aliases that have their own; an alias
    /// left out sends `signature`. On a patch, each entry sets that alias's
    /// signature (an empty one removes it) and omitted aliases are unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias_signatures: Option<Vec<AliasSignature>>,
}

impl From<crate::email::service::settings::Settings> for Settings {
    fn from(service_settings: crate::email::service::settings::Settings) -> Self {
        Settings {
            signature_on_replies_forwards: Some(service_settings.signature_on_replies_forwards),
            signature: service_settings.signature,
            read_receipts_enabled: Some(service_settings.read_receipts_enabled),
            alias_signatures: Some(service_settings.alias_signatures),
        }
    }
}
