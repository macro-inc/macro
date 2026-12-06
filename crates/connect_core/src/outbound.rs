//! What every vendor client shares: its user agent and how it reads a
//! vendor's failures.

pub mod vendor;

/// Sent on every vendor request, OAuth and MCP. Some vendors (Coda) reject
/// requests without one.
pub const USER_AGENT: &str = concat!(
    "MacroConnect/",
    env!("CARGO_PKG_VERSION"),
    " (+https://macro.com)"
);
