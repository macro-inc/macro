//! What each auth mode in [`crate::modes`] can do, so a suite runs the steps
//! a mode supports and skips the rest by name, never silently.

use connector_core::provider_def::{ConnectDef, FormCredential, ProviderDef};

/// The steps of a journey a mode supports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caps {
    /// The user consents on the vendor's page (OAuth, app install, MCP);
    /// otherwise the hosted page is only a form.
    pub consent_page: bool,
    /// Credentials expire: the stored row has `expires_at`.
    pub expires: bool,
    /// The service can get a new credential without the user (refresh
    /// token, a token minted from the app key, client credentials re-run).
    pub refreshes: bool,
    /// Disconnecting ends the grant at the vendor too.
    pub revokes_upstream: bool,
    /// Two vendor accounts are two connections. Not for MCP servers: the
    /// account is the server itself, one connection per user per server.
    pub separate_accounts: bool,
}

/// The capabilities of the mode named `name` (a [`crate::modes`] function
/// name). Definitions in the conformance suite use [`for_def`].
pub fn caps(name: &str) -> Caps {
    let c = |consent_page, expires, refreshes, revokes_upstream, separate_accounts| Caps {
        consent_page,
        expires,
        refreshes,
        revokes_upstream,
        separate_accounts,
    };
    match name {
        "oauth_code" => c(true, false, true, true, true),
        "oauth_pkce_rotating" => c(true, true, true, true, true),
        "shop_scoped" => c(true, false, false, false, true),
        "nested_token" => c(true, false, false, true, true),
        "app_install" => c(true, true, true, false, true),
        "api_key" => c(false, false, false, false, true),
        "basic" => c(false, false, false, false, true),
        "client_credentials" => c(false, true, true, false, true),
        "mcp_cimd" => c(true, true, true, true, false),
        "mcp_dcr" => c(true, true, true, true, false),
        "mcp_catalog" => c(true, true, true, true, false),
        "oauth_alias" => c(true, true, true, true, true),
        other => panic!("no capabilities written down for mode {other}"),
    }
}

/// The capabilities a resolved definition ([`crate::defs::resolve`])
/// implies when its vendor is `Profile::from_def(def)`, untuned (for an
/// alias sharing its parent's app, the parent's vendor serving the alias). They follow from the definition
/// alone, so a mistake in one part (a revoke URL, a token pointer, a
/// classify hook) fails the journey step that uses it:
///
/// - consent page: anything but a form;
/// - expires and refreshes: every kind but a key or password form
///   (`from_def`'s vendors issue reusable refresh tokens and hour-long
///   tokens for OAuth and MCP, mint installation tokens again, and re-run
///   client credentials);
/// - revokes upstream: an OAuth definition with a `revoke_url` (unless its
///   revoker hook is `revoke_never`) or the `github_revoke` hook, or an MCP
///   server (its authorization server revokes) without `revoke_never`;
/// - separate accounts: anything but an MCP server (`mcp_oauth`, or OAuth
///   code with an `mcp_endpoint`) without an `identify.tool`, whose account
///   is the server itself.
///
/// Panics on an unresolved definition (no `connect`).
pub fn for_def(def: &ProviderDef) -> Caps {
    let connect = def
        .connect
        .as_ref()
        .unwrap_or_else(|| panic!("{}: no connect; resolve the definition first", def.id.0));
    // An MCP server's account is the server itself: one connection per
    // user per server, whoever signs in.
    let mcp_server = def.api.as_ref().is_some_and(|a| a.mcp_endpoint.is_some());
    // Unless a tool says who consented.
    let named = def.identify.as_ref().is_some_and(|i| i.tool.is_some());
    let revoker = def.hooks.get("revoker").map(String::as_str);
    let (consent_page, refreshes, revokes_upstream, separate_accounts) = match connect {
        ConnectDef::Oauth2Code { revoke_url, .. } => (
            true,
            true,
            match revoker {
                Some("revoke_never") => false,
                Some("github_revoke") => true,
                _ => revoke_url.is_some(),
            },
            !mcp_server || named,
        ),
        ConnectDef::AppInstall { .. } => (true, true, false, true),
        ConnectDef::Form { credential, .. } => (
            false,
            matches!(credential, FormCredential::ClientCredentials { .. }),
            false,
            true,
        ),
        ConnectDef::McpOauth { .. } => (true, true, revoker != Some("revoke_never"), named),
    };
    Caps {
        consent_page,
        expires: refreshes,
        refreshes,
        revokes_upstream,
        separate_accounts,
    }
}
