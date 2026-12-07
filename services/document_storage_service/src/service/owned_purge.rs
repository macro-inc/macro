use std::sync::Arc;

use entity_registry_core::{OwnedPurgeOutcome, Owner, PurgeOwnedEntity, RegisteredEntityType};
use uuid::Uuid;

#[derive(Debug)]
pub(crate) enum PurgeError {
    Unsupported,
    Failed,
}

/// The owning services the route purges through, one per kind DSS owns.
pub(crate) struct OwnedPurgeState<D, C, P> {
    documents: Arc<D>,
    chats: Arc<C>,
    projects: Arc<P>,
}

impl<D, C, P> OwnedPurgeState<D, C, P> {
    pub(crate) fn new(documents: Arc<D>, chats: Arc<C>, projects: Arc<P>) -> Self {
        Self {
            documents,
            chats,
            projects,
        }
    }
}

impl<D, C, P> Clone for OwnedPurgeState<D, C, P> {
    fn clone(&self) -> Self {
        Self {
            documents: Arc::clone(&self.documents),
            chats: Arc::clone(&self.chats),
            projects: Arc::clone(&self.projects),
        }
    }
}

impl<D, C, P> OwnedPurgeState<D, C, P>
where
    D: PurgeOwnedEntity,
    C: PurgeOwnedEntity,
    P: PurgeOwnedEntity,
{
    pub(crate) async fn purge(
        &self,
        entity_type: RegisteredEntityType,
        entity_id: Uuid,
        owner: &Owner,
    ) -> Result<OwnedPurgeOutcome, PurgeError> {
        let purged = match entity_type {
            RegisteredEntityType::Document => self.documents.purge_owned(entity_id, owner).await,
            RegisteredEntityType::Chat => self.chats.purge_owned(entity_id, owner).await,
            RegisteredEntityType::Project => self.projects.purge_owned(entity_id, owner).await,
            RegisteredEntityType::AgentSession
            | RegisteredEntityType::ScheduledAction
            | RegisteredEntityType::ExternalChat => {
                tracing::warn!("this kind does not support DSS team cleanup");
                return Err(PurgeError::Unsupported);
            }
        };
        purged.map_err(|error| {
            tracing::error!(error = ?error, "unable to purge the owned entity");
            PurgeError::Failed
        })
    }
}

#[cfg(test)]
mod test;
