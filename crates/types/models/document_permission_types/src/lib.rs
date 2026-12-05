//! Shared document permission claims, independent of token signing and storage.

#![deny(missing_docs)]

use macro_user_id::user_id::MacroUserIdStr;
use permissions_types::share_permission::access_level::AccessLevel;
use utoipa::ToSchema;

#[expect(
    missing_docs,
    reason = "Preserve the existing token schema without a description."
)]
#[derive(Debug, serde::Serialize, serde::Deserialize, ToSchema)]
pub struct DocumentPermissionsToken {
    /// The users id if present
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_id: Option<MacroUserIdStr<'static>>,
    /// The document id
    pub document_id: String,
    /// The access level of the user for the document
    pub access_level: AccessLevel,
    /// The expiration time of the token
    pub exp: usize,
    /// The issuer of the token
    pub iss: String,
}
