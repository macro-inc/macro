//! What each auth mode in [`crate::modes`] can do, so a suite runs the steps
//! a mode supports and skips the rest by name, never silently.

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
/// name), or of a definition's mode in the conformance suite.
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
        other => panic!("no capabilities written down for mode {other}"),
    }
}
