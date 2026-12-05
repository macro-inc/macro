/// The name of the cookie that contains the JWT access token
pub static MACRO_ACCESS_TOKEN_COOKIE: &str = "macro-access-token";
pub static MACRO_REFRESH_TOKEN_COOKIE: &str = "macro-refresh-token";
pub static MACRO_REFRESH_TOKEN_HEADER: &str = "x-macro-refresh-token";

/// Header carrying the shared key for internal service authorization.
pub const INTERNAL_API_KEY_HEADER: &str = "x-internal-auth-key";
/// Header carrying the acting Macro user ID for internal service authorization.
pub const INTERNAL_MACRO_USER_ID_HEADER: &str = "x-internal-macro-user-id";
