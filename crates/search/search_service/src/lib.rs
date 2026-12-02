//! Facade over the split `search_service` crates, kept so imports such as
//! `search_service::domain::...` keep working. New code should depend on the layer it
//! needs:
//! - `search_service_core`: the domain: models, ports and services. No I/O.
//! - `search_service_inbound`: the inbound adapters: HTTP routes, AI tools, workers and listeners that drive the core.
//! - `search_service_outbound`: the outbound adapters behind the core's ports: storage, queues and external clients.

pub use search_service_inbound::api;

/// The domain: models, ports and services. No I/O (`search_service_core`).
pub use search_service_core as domain;

/// The outbound adapters behind the core's ports: storage, queues and external clients (`search_service_outbound`).
pub use search_service_outbound as outbound;

// Re-exports for consumers
pub use api::context::SearchHandlerState;

pub use api::router as search_router;

pub use api::swagger::ApiDoc as SearchApiDoc;

pub use domain::operator_names::SearchPeopleNames;

pub use domain::search_allowance::SearchTokenBuckets;

pub use domain::search_lanes::{LanePolicy, SearchLanes};

pub use domain::term_matching::TermMatchingRollout;

pub use outbound::people_names::ContactsPeopleNames;

pub use outbound::term_matching::{FlaggedTermMatching, LocalTermMatching};
