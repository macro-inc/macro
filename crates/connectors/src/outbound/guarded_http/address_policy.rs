//! Which addresses connections to a user's MCP server may reach: the rules
//! are `public_address`'s.

pub use public_address::{AddressPolicy, is_public};

/// The URL names a host the policy refuses.
#[derive(Debug, thiserror::Error)]
#[error("refusing to connect to `{host}`: not a public address")]
pub struct RefusedAddress {
    pub(crate) host: String,
}

