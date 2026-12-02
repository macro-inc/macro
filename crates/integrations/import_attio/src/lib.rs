//! Read-only Attio CRM inventory for the reviewed importer in `crates/integrations/import`,
//! read through Attio's REST v2 API on the user's connected Attio app.
#![deny(missing_docs)]

/// The workspace's typed records and the read port.
pub mod domain;
/// The fixed REST reads through a user's connected Attio.
pub mod outbound;
/// A labelled stand-in workspace of synthetic records (feature `standin`).
#[cfg(any(test, feature = "standin"))]
pub mod standin;
