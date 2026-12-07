//! Normalized GraphQL cache engine (Phase 1: pure, native-tested core).
//!
//! Design doc: `apps/web/docs/graphql-normalized-cache-plan.md`.

pub mod calendar;
pub mod channel_timeline;
pub mod codec;
pub mod denormalize;
pub mod deps;
pub mod document;
pub mod engine;
pub mod entity_resolver;
pub mod field_changes;
pub mod identity;
pub mod link_patch;
pub use cache_schema as meta;
pub mod normalize;
pub mod page_retention;
pub mod people;
pub mod predicate;
pub mod query_inspection;
mod query_path;
pub mod queue;
pub mod record_selection;
pub mod replay;
pub mod revision;
pub mod schema_change;
pub mod search;
pub mod store;
pub mod sync;
pub mod value;

/// Rebasable task-dependency optimistic intent.
pub mod task_dependency;
