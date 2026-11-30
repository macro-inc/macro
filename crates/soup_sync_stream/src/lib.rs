//! Streamed cache sync for Soup GraphQL.
//!
//! `POST /soup/graphql/stream` runs the lanes of a sync pass, Soup and calendar
//! queries the server plans from the client's saved lane state, page by page,
//! following each page's cursor, and writes every page as one NDJSON line. The
//! wire format is the shared contract in
//! `docs/architecture/streamed-cache-sync.md`.
//!
//! This crate holds the transport-free part: request parsing, the protocol
//! version first, and planning ([`SyncPlan::from_json`], [`PROTOCOL_VERSIONS`]),
//! the lane catalog, the lane loop over a [`PageExecutor`] and the NDJSON
//! lines it writes ([`ndjson_stream`]), and the page slots streams take turns
//! on ([`PageTurns`]). The service mounting the route supplies authentication
//! and the executor.
#![deny(missing_docs)]

mod calendar;
mod catalog;
mod frame;
mod lane;
mod plan;
mod request;
mod runner;
#[cfg(test)]
mod test_support;
mod turns;

pub use calendar::MaterializedRange;
pub use catalog::{LANE_QUERIES, LaneQuery};
pub use lane::{LaneError, LaneId, LaneRoom, PageBudget};
pub use request::{PROTOCOL_VERSIONS, RequestError, SyncPlan};
pub use runner::{PAGE_TIMEOUT, PageCharge, PageExecutor, ndjson_stream};
pub use turns::{PageTurn, PageTurns, StreamTurns, TurnUsage};
