//! Observations of real minted JWTs used only by inbound tests.

use macro_sync_service_jwt::DocumentPermissionToken;
use macro_user_id::user_id::MacroUserIdStr;
use permissions_types::share_permission::access_level::AccessLevel;

#[derive(serde::Deserialize)]
pub(crate) struct MintedClaims {
    #[serde(default)]
    pub(crate) user_id: Option<MacroUserIdStr<'static>>,
    pub(crate) access_level: AccessLevel,
    #[serde(default)]
    pub(crate) actor: Option<String>,
}

pub(crate) fn decode_permission_token(
    token: &DocumentPermissionToken,
    jwt_secret: &str,
) -> Result<MintedClaims, impl std::fmt::Debug> {
    macro_sync_service_jwt::decode(token.as_str(), jwt_secret)
}
