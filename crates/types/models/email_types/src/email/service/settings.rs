use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use uuid::Uuid;

/// The most alias signatures an inbox lists. An inbox's send-as aliases are a
/// short list; sending looks an alias up by its address, never through this.
pub const MAX_ALIAS_SIGNATURES: i64 = 100;

/// The signature of one send-as alias of an inbox. An alias without one sends
/// the inbox's own signature.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct AliasSignature {
    /// The alias's address, in lower case.
    pub email_address: String,
    /// Signature HTML. In a patch, an empty string removes the alias's own
    /// signature so it sends the inbox's again.
    pub signature: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ToSchema)]
pub struct Settings {
    pub link_id: Uuid,
    pub signature_on_replies_forwards: bool,
    pub signature: Option<String>,
    pub read_receipts_enabled: bool,
    /// The signatures of the inbox's send-as aliases that have their own,
    /// ordered by address.
    pub alias_signatures: Vec<AliasSignature>,
}

impl Settings {
    pub fn new(
        db_settings: crate::email::db::settings::Settings,
        alias_signatures: Vec<AliasSignature>,
    ) -> Self {
        Settings {
            link_id: db_settings.link_id,
            signature_on_replies_forwards: db_settings.signature_on_replies_forwards,
            signature: db_settings.signature,
            read_receipts_enabled: db_settings.read_receipts_enabled,
            alias_signatures,
        }
    }
}

/// A partial update to a link's settings. `None` fields are left unchanged.
#[derive(Debug, Clone)]
pub struct SettingsPatch {
    pub link_id: Uuid,
    pub signature_on_replies_forwards: Option<bool>,
    pub signature: Option<String>,
    pub read_receipts_enabled: Option<bool>,
    /// Aliases whose signature changes; aliases left out keep theirs.
    pub alias_signatures: Option<Vec<AliasSignature>>,
}

impl SettingsPatch {
    pub fn new(api_settings: crate::email::api::settings::Settings, link_id: Uuid) -> Self {
        SettingsPatch {
            link_id,
            signature_on_replies_forwards: api_settings.signature_on_replies_forwards,
            signature: api_settings.signature,
            read_receipts_enabled: api_settings.read_receipts_enabled,
            alias_signatures: api_settings.alias_signatures,
        }
    }
}
