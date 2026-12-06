//! One provider definition and vendor profile per auth mode the service
//! supports. Definitions live in `fixtures/modes/*.yaml`.
//!
//! Each catalog mode's provider ID, definition file and profile name are the
//! mode's name (`oauth_code`, ...). Every profile knows the accounts `alice`
//! and `bob`. The MCP modes' profiles are named by their server's host.
//!
//! | Mode | Client auth | Refresh | Token life | Dead token |
//! |---|---|---|---|---|
//! | `oauth_code` | Basic | reusable | never expires | 401 |
//! | `oauth_pkce_rotating` | body, PKCE | rotating | 1 hour | 401 |
//! | `shop_scoped` | body | none | never expires | 401 |
//! | `nested_token` | Basic | none | never expires | 200 `ok:false` |
//! | `app_install` | Basic (user sign-in) | minted again | 1 hour | 401 |
//! | `api_key`, `basic` | n/a | n/a | n/a | 401 |
//! | `client_credentials` | Basic (the user's client) | minted again | 1 hour | 401 |
//! | `mcp_cimd`, `mcp_dcr` | public / DCR's choice, PKCE | rotating | 1 hour | 401 + `resource_metadata` |

use connector_core::model::{ClientAuth, ConnectTarget};
use connector_core::provider_def::ProviderDef;
use url::Url;

use crate::defs;
use crate::vendor::{McpRegistration, Profile};

/// The MCP server URL of [`mcp_cimd`].
pub const MCP_CIMD_SERVER: &str = "https://mcp.cimd.example.com/mcp";
/// The MCP server URL of [`mcp_dcr`].
pub const MCP_DCR_SERVER: &str = "https://mcp.dcr.example.com/mcp";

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

/// The definition in `fixtures/modes/<name>.yaml`, parsed.
fn def(name: &str, text: &str) -> ProviderDef {
    defs::parse(text).unwrap_or_else(|e| panic!("fixtures/modes/{name}.yaml: {e}"))
}

fn catalog(name: &'static str, text: &str, tune: impl FnOnce(Profile) -> Profile) -> Mode {
    let def = def(name, text);
    let profile = Profile::from_def(&def).unwrap_or_else(|e| panic!("{name}: {e}"));
    Mode {
        name,
        target: ConnectTarget::Provider(def.id.clone()),
        def: Some(def),
        profile: tune(profile),
    }
}

fn mcp(name: &'static str, server: &str, registration: McpRegistration) -> Mode {
    let url = Url::parse(server).unwrap_or_else(|e| panic!("{server}: {e}"));
    Mode {
        name,
        def: None,
        profile: Profile::mcp(&url, registration),
        target: ConnectTarget::McpServer(url),
    }
}

/// OAuth code, Notion-like: client auth Basic, a required `Notion-Version`
/// header, identify by JSON pointers.
pub fn oauth_code() -> Mode {
    catalog(
        "oauth_code",
        include_str!("../fixtures/modes/oauth_code.yaml"),
        |p| {
            p.client_auth(ClientAuth::Basic)
                .refresh(true, false)
                .token_ttl(None)
        },
    )
}

/// OAuth code with PKCE and rotating refresh tokens, Google-like: client auth
/// in the body, one-hour tokens, `access_type=offline`, per-API hosts reached
/// by absolute URL, 403 `rateLimitExceeded`.
pub fn oauth_pkce_rotating() -> Mode {
    catalog(
        "oauth_pkce_rotating",
        include_str!("../fixtures/modes/oauth_pkce_rotating.yaml"),
        |p| {
            p.client_auth(ClientAuth::Post)
                .pkce_required(true)
                .refresh(true, true)
                .token_ttl(Some(3600))
                .account("alice", "alice@example.com")
                .account("bob", "bob@example.com")
        },
    )
}

/// Shop-scoped hosts, Shopify-like: the shop asked first and kept in config,
/// `{shop}.myshopify.com`, `X-Shopify-Access-Token`.
pub fn shop_scoped() -> Mode {
    catalog(
        "shop_scoped",
        include_str!("../fixtures/modes/shop_scoped.yaml"),
        |p| {
            p.client_auth(ClientAuth::Post)
                .refresh(false, false)
                .token_ttl(None)
        },
    )
}

/// Nested token and 200 `ok:false`, Slack-like: the user token at
/// `authed_user.access_token`, the `slack_ok_false` classify hook, `auth.revoke`.
pub fn nested_token() -> Mode {
    catalog(
        "nested_token",
        include_str!("../fixtures/modes/nested_token.yaml"),
        |p| {
            p.client_auth(ClientAuth::Basic)
                .refresh(false, false)
                .token_ttl(None)
        },
    )
}

/// GitHub App install: an install page, `installation_id` in config, hourly
/// installation tokens minted with the app's key.
pub fn app_install() -> Mode {
    catalog(
        "app_install",
        include_str!("../fixtures/modes/app_install.yaml"),
        |p| p.client_auth(ClientAuth::Basic).token_ttl(Some(3600)),
    )
}

/// An API key typed into a form and checked by identify, SendGrid-like.
pub fn api_key() -> Mode {
    catalog(
        "api_key",
        include_str!("../fixtures/modes/api_key.yaml"),
        |p| p,
    )
}

/// Username and password typed into a form, sent as HTTP Basic.
pub fn basic() -> Mode {
    catalog("basic", include_str!("../fixtures/modes/basic.yaml"), |p| p)
}

/// Client credentials the user types; the service mints and re-mints the token.
pub fn client_credentials() -> Mode {
    catalog(
        "client_credentials",
        include_str!("../fixtures/modes/client_credentials.yaml"),
        |p| p.client_auth(ClientAuth::Basic).token_ttl(Some(3600)),
    )
}

/// An MCP server named by URL whose authorization server takes CIMD clients.
pub fn mcp_cimd() -> Mode {
    mcp("mcp_cimd", MCP_CIMD_SERVER, McpRegistration::Cimd)
}

/// An MCP server named by URL whose authorization server takes only DCR.
pub fn mcp_dcr() -> Mode {
    mcp("mcp_dcr", MCP_DCR_SERVER, McpRegistration::Dcr)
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

#[cfg(test)]
mod test;
