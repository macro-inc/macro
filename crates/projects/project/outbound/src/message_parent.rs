//! Initiative identity for discussions, through the messages domain's port.

use std::{future::Future, pin::Pin};

use {messages_core::ports::InitiativeParentFacts, messages_core::ports::InitiativeParentReader};
use uuid::Uuid;

use project_core::{
    lookup::{InitiativeLookup, InitiativeReader},
    models::InitiativeId,
    ports::InitiativeRepo,
};

/// Messages adapter over the owning initiative identity lookup.
///
/// This supplies internal identity facts; callers still authorize access separately.
#[derive(Clone)]
pub struct InitiativeMessageParentReader<R>(InitiativeLookup<R>);

impl<R: InitiativeRepo> InitiativeMessageParentReader<R> {
    /// Compose the messages identity reader from the initiative repository.
    pub fn new(repo: R) -> Self {
        Self(InitiativeLookup::new(repo))
    }
}

impl<R: InitiativeRepo> InitiativeParentReader for InitiativeMessageParentReader<R> {
    fn read_initiative_parent(
        &self,
        id: Uuid,
    ) -> Pin<
        Box<
            dyn Future<Output = Result<Option<InitiativeParentFacts>, rootcause::Report>>
                + Send
                + '_,
        >,
    > {
        Box::pin(async move {
            let basic = self
                .0
                .read_basic(InitiativeId::from_uuid(id))
                .await
                .map_err(rootcause::Report::new)?;
            Ok(basic.map(|basic| InitiativeParentFacts {
                name: basic.name,
                owner_id: basic.owner_id.to_string(),
            }))
        })
    }
}
