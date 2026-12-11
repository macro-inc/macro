#![deny(missing_docs)]
//! Pipedream as a source of connections, from Macro's own rows only:
//! `pipedream_mcp_connections` rows with `provider = 'pipedream'`, listed
//! so users see and remove what they held. Pipedream itself is never
//! called (the catalog deprecates every Pipedream row): connecting is
//! refused, calls fail as unavailable, and removing revokes nothing.

mod repo;
mod source;

pub use repo::{PipedreamRepo, PipedreamRow};
pub use source::{ID, PipedreamSource, unavailable};
