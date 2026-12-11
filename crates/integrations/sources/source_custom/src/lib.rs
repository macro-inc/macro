#![deny(missing_docs)]
//! The custom source: the MCP servers a user added by URL, signed in to with
//! Macro's own OAuth client and dialed in process. It keeps them as the
//! process's `ServerDirectory`, and has no catalog of its own. It reads the
//! `mcp_servers` rows at every address outside Macro's built-in directory
//! (`integrations_outbound::overlays`); rows inside it are the native
//! source's.

mod server_directory;
mod server_icon;
mod source;

pub use source::{CustomSource, ID};
