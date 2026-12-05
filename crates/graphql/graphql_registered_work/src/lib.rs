//! Inert GraphQL stubs left by the removed registered work feature: the types
//! of the `registeredWork` list under the viewer (resolved in `complete_graph`,
//! always empty) and the `registeredWorkUpdates` subscription, which never
//! sends. Clients built before the removal still name them, and a document
//! naming a missing field or type fails whole. Remove after 2027-01-05.
#![deny(missing_docs)]
#![deny(clippy::missing_docs_in_private_items)]

/// The removed registration and patch objects, uninhabited.
mod objects;
/// The `registeredWorkUpdates` subscription, which never sends.
mod subscriptions;

pub use objects::{
    GraphqlRegisteredWork, GraphqlRegisteredWorkInvalidate, GraphqlRegisteredWorkPatch,
    GraphqlRegisteredWorkRemove, GraphqlRegisteredWorkUpsert,
};
pub use subscriptions::RegisteredWorkSubscriptionRoot;
