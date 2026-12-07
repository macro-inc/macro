#![deny(missing_docs)]
//! The connector service as production wires it, in one process, for the
//! whole-stack suite in `tests/suite`.
//!
//! - [`stack`]: [`Stack`], the `connector_inbound` routers over the real
//!   `ConnectorService` and `DefinitionCatalog`, on the `connector_outbound`
//!   Postgres adapters, a fake-KMS vault, the production Macro token check and
//!   the testkit's `FakeVendor` as the only way out.
//! - [`api`]: the private API as Macro calls it: requests with a Macro token,
//!   answers read whole or frame by frame.
//! - [`browser`]: a browser on the public router: the hosted page's HTML,
//!   redirects, the vendor's consent page and the OAuth callback.
//! - [`client`]: [`EdgeClient`], the inbound port traits over the routers,
//!   so the testkit's trait suites run through the edge.
//! - [`rows`]: the service's own tables, read raw.
//! - [`leaks`]: canary scans over everything that left the service and
//!   everything it stored.

pub mod api;
pub mod browser;
pub mod client;
pub mod leaks;
pub mod rows;
pub mod stack;

pub use api::{ApiError, Reply};
pub use browser::{ConnectRun, HttpBrowser};
pub use client::{EdgeClient, OverHttp};
pub use stack::Stack;
