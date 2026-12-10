//! Part of `agent_permissions`: the Postgres store, the document-kind lookup
//! the SDK kind table's catalog and the `enable-agent-permissions` flag.

#![deny(missing_docs)]

pub mod flag;
pub mod pg;
pub mod pg_document_kinds;
pub mod sdk_catalog;
