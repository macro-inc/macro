//! Search arguments and hits shared by the OpenSearch client and the code
//! that calls it, with no I/O. `opensearch_client` re-exports each one at its
//! old path.

pub mod agent_sessions;
pub mod calendar_events;
pub mod call_records;
pub mod channels;
pub mod documents;
pub mod emails;
pub mod model;
pub mod unified;
