#![deny(missing_docs)]
//! Part of `project`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Outbound (driven) adapters for initiatives.

#[cfg(feature = "messages")]
mod message_parent;

#[cfg(feature = "messages")]
pub use message_parent::InitiativeMessageParentReader;

#[cfg(feature = "resources")]
pub mod resources;

#[cfg(feature = "postgres")]
mod pg_initiative_repo;

#[cfg(feature = "postgres")]
pub use pg_initiative_repo::PgInitiativeRepo;
pub mod event_publisher;

#[cfg(feature = "resources")]
mod assignees;

#[cfg(feature = "resources")]
pub use assignees::InitiativeAssigneeAdapter;
