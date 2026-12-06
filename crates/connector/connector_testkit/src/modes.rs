//! One provider definition and vendor profile per auth mode the service
//! supports. Definitions live in `fixtures/modes/*.yaml`.

use connector_core::model::ConnectTarget;
use connector_core::provider_def::ProviderDef;

use crate::vendor::Profile;

/// An auth mode, ready to install: the definition goes in the catalog, the
/// profile in the vendor.
#[derive(Clone, Debug)]
pub struct Mode {
    /// Short name, e.g. `oauth_code`.
    pub name: &'static str,
    /// The catalog definition; `None` for an MCP server named by URL.
    pub def: Option<ProviderDef>,
    /// The vendor that plays it.
    pub profile: Profile,
    /// What Macro passes to `Connect::begin`.
    pub target: ConnectTarget,
}

/// OAuth code, Notion-like: client auth Basic, a required `Notion-Version`
/// header, identify by JSON pointers.
pub fn oauth_code() -> Mode {
    todo!("modes::oauth_code")
}

/// OAuth code with PKCE and rotating refresh tokens, Google-like: client auth
/// in the body, one-hour tokens, `access_type=offline`, per-API hosts reached
/// by absolute URL, 403 `rateLimitExceeded`.
pub fn oauth_pkce_rotating() -> Mode {
    todo!("modes::oauth_pkce_rotating")
}

/// Shop-scoped hosts, Shopify-like: the shop asked first and kept in config,
/// `{shop}.myshopify.com`, `X-Shopify-Access-Token`.
pub fn shop_scoped() -> Mode {
    todo!("modes::shop_scoped")
}

/// Nested token and 200 `ok:false`, Slack-like: the user token at
/// `authed_user.access_token`, the `slack_ok_false` classify hook, `auth.revoke`.
pub fn nested_token() -> Mode {
    todo!("modes::nested_token")
}

/// GitHub App install: an install page, `installation_id` in config, hourly
/// installation tokens minted with the app's key.
pub fn app_install() -> Mode {
    todo!("modes::app_install")
}

/// An API key typed into a form and checked by identify, SendGrid-like.
pub fn api_key() -> Mode {
    todo!("modes::api_key")
}

/// Username and password typed into a form, sent as HTTP Basic.
pub fn basic() -> Mode {
    todo!("modes::basic")
}

/// Client credentials the user types; the service mints and re-mints the token.
pub fn client_credentials() -> Mode {
    todo!("modes::client_credentials")
}

/// An MCP server named by URL whose authorization server takes CIMD clients.
pub fn mcp_cimd() -> Mode {
    todo!("modes::mcp_cimd")
}

/// An MCP server named by URL whose authorization server takes only DCR.
pub fn mcp_dcr() -> Mode {
    todo!("modes::mcp_dcr")
}

/// Every mode above.
pub fn all() -> Vec<Mode> {
    vec![
        oauth_code(),
        oauth_pkce_rotating(),
        shop_scoped(),
        nested_token(),
        app_install(),
        api_key(),
        basic(),
        client_credentials(),
        mcp_cimd(),
        mcp_dcr(),
    ]
}
