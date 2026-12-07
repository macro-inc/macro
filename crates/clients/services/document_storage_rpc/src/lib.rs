#![deny(missing_docs)]

//! The internal document storage API. The generated wire types are private.
//! Callers use domain types through [Cleanup] and [client::DssRpcClient].

use std::future::Future;

use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use uuid::Uuid;

pub mod client;
mod convert;
mod errors;
pub mod server;

pub use errors::{DssRpcError, ErrorCode, ErrorResponse};

mod proto {
    tonic::include_proto!("document_storage.v1");
    pub const DESCRIPTORS: &[u8] = include_bytes!(env!("MACRO_RPC_DESCRIPTOR_SET"));
}

#[cfg(test)]
mod test;

/// The entity kinds whose permanent deletion DSS owns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnedEntityKind {
    /// A document.
    Document,
    /// A chat.
    Chat,
    /// A project.
    Project,
}

/// A permanent deletion that succeeds only if the entity is gone or still
/// belongs to the expected owner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedEntityPurge {
    /// The kind of entity DSS should purge.
    pub kind: OwnedEntityKind,
    /// The entity to purge.
    pub entity_id: Uuid,
    /// The owner recorded by the caller.
    pub owner: Owner,
}

/// Reference to the guide seeded for a new user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StarterGuide {
    /// The guide's document ID.
    pub document_id: Uuid,
    /// The display name.
    pub document_name: String,
}

/// Account and team lifecycle operations owned by DSS.
pub trait Cleanup: Send + Sync + 'static {
    /// The implementation's service or transport error.
    type Error: std::error::Error + Send + Sync + 'static;

    /// Delete the documents, chats, and projects belonging to this user.
    fn delete_user_items(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Delete a team-owned entity if its current owner matches the request.
    fn purge_owned_entity(
        &self,
        request: OwnedEntityPurge,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Erase the team's password vault before removing team metadata.
    fn purge_team_vault(
        &self,
        team_id: Uuid,
    ) -> impl Future<Output = Result<(), Self::Error>> + Send;

    /// Seed the acting user's starter documents. Send this call only once.
    fn initialize_starter_docs(
        &self,
        acting_user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<StarterGuide>, Self::Error>> + Send;
}
