//! Search Service Library - exposes API routes for integration into other services

pub mod api;
mod domain;
mod outbound;

// Re-exports for consumers
pub use api::context::SearchHandlerState;
pub use api::router as search_router;
pub use api::swagger::ApiDoc as SearchApiDoc;
pub use domain::operator_names::{NamedAgent, SearchAgentNames, SearchPeopleNames};
pub use domain::search_allowance::SearchTokenBuckets;
pub use domain::search_lanes::{LanePolicy, SearchLanes};
pub use domain::term_matching::TermMatchingRollout;
pub use outbound::agent_names::BotAgentNames;
pub use outbound::people_names::ContactsPeopleNames;
pub use outbound::term_matching::{FlaggedTermMatching, LocalTermMatching};
