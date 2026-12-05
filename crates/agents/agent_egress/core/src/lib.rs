#![deny(missing_docs)]
//! Credential-stamping egress for agent sandboxes.
//!
//! An agent session runs in a sandbox executing model-authored code with
//! every permission allowed. Anything handed to that sandbox has been handed
//! to the model, so the sandbox holds exactly one secret: a short-lived
//! session token minted by the harness. Every upstream credential - the
//! tokens that spend the owner's connected apps and custom servers, GitHub
//! App installation tokens - stays here, and is stamped onto requests as
//! they pass through.
//!
//! That is the whole point of the indirection. A proxy that only forwarded
//! bytes would be pointless; this one is the single place where "which
//! upstream, on whose behalf, with which credential" is decided, and so also
//! the single place where it can be scoped, refused, and logged.
//!
//! One request, end to end:
//!
//! 1. the sandbox calls the proxy, presenting its session token
//! 2. [`ports::SessionAuthority`] turns that token into a
//!    [`model::SessionGrant`] - which session, and whose credentials it may
//!    spend - or refuses it because the token is bad, expired, or the session
//!    has since closed
//! 3. one of two credential ports resolves the destination:
//!    [`ports::McpCredentials`] asks the connectors service for *that
//!    owner's* connections, narrowed to what the session's agent was given
//!    ([`model::SessionGrant::selection`]), and produces the upstream and
//!    credential of the one connection that counts for the app or server -
//!    or refuses a destination the agent was not given - or
//!    [`ports::GithubTokens`] mints an installation token scoped to the
//!    session's own repository
//! 4. the service strips the sandbox's own credentials from the request and
//!    hands it to [`ports::Forwarder`] with the upstream one stamped on
//!
//! Steps 2 and 3 are the substance and live in
//! [`service::EgressServiceImpl`]. Step 4's byte-shovelling is deliberately a
//! port: forwarding is transport mechanics, and keeping it outside lets the
//! decisions be tested without a socket.
//!
//! The sandbox never names a destination, and that is the property everything
//! else rests on. For MCP it names an app slug, which resolves only through
//! the explicitly selected requester or owner's connections, and only when
//! the session's agent was given the app. Those identities come only from
//! authenticated session/turn facts; cross-account tool calls wait for the
//! selected account's approval. Scope headers are stamped by the proxy and
//! never accepted from generated code.
//! For a custom server it names a digest of the server's URL, which likewise
//! resolves only through the owner's own connections: the URL and the grant
//! stay here, and the sandbox cannot point the proxy at a URL of its choosing.
//! For git it names nothing at all: the repository comes from the session's
//! grant, and the endpoint from a three-entry allowlist.
//!
//! The domain: what a session may reach, and with whose credentials.

/// Holding an MCP tool call until the session's owner approves it.
pub mod approval;
/// Failures a proxied call can end in.
pub mod error;
/// Vocabulary: grants, slugs, targets, and the transport-neutral request and
/// response the service passes through.
pub mod model;
/// A response body that logs how long it lived and how it ended.
pub mod observed_body;
/// The capabilities the service needs from the outside.
pub mod ports;
/// The service itself.
pub mod service;
