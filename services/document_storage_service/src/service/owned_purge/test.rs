use std::sync::{Arc, Mutex};

use rootcause::Report;
use uuid::Uuid;

use super::{OwnedPurgeState, PurgeError};
use entity_registry_core::{OwnedPurgeOutcome, Owner, PurgeOwnedEntity, RegisteredEntityType};

const ENTITY: Uuid = Uuid::from_u128(0xe1);
const TEAM: Uuid = Uuid::from_u128(0x7ea);

/// An owning service that records each purge and answers the same way.
struct FakePurger {
    answer: Option<OwnedPurgeOutcome>,
    calls: Mutex<Vec<(Uuid, Owner)>>,
}

impl FakePurger {
    fn answering(answer: OwnedPurgeOutcome) -> Arc<Self> {
        Arc::new(Self {
            answer: Some(answer),
            calls: Mutex::default(),
        })
    }

    fn failing() -> Arc<Self> {
        Arc::new(Self {
            answer: None,
            calls: Mutex::default(),
        })
    }

    fn calls(&self) -> Vec<(Uuid, Owner)> {
        self.calls.lock().unwrap().clone()
    }
}

impl PurgeOwnedEntity for FakePurger {
    async fn purge_owned(
        &self,
        entity_id: Uuid,
        expected_owner: &Owner,
    ) -> Result<OwnedPurgeOutcome, Report> {
        self.calls
            .lock()
            .unwrap()
            .push((entity_id, expected_owner.clone()));
        self.answer
            .ok_or_else(|| rootcause::report!("injected purge failure"))
    }
}

struct Services {
    documents: Arc<FakePurger>,
    chats: Arc<FakePurger>,
    projects: Arc<FakePurger>,
}

impl Services {
    fn all_answering(answer: OwnedPurgeOutcome) -> Self {
        Self {
            documents: FakePurger::answering(answer),
            chats: FakePurger::answering(answer),
            projects: FakePurger::answering(answer),
        }
    }

    fn calls(&self) -> [Vec<(Uuid, Owner)>; 3] {
        [
            self.documents.calls(),
            self.chats.calls(),
            self.projects.calls(),
        ]
    }

    fn state(&self) -> OwnedPurgeState<FakePurger, FakePurger, FakePurger> {
        OwnedPurgeState::new(
            self.documents.clone(),
            self.chats.clone(),
            self.projects.clone(),
        )
    }
}

#[tokio::test]
async fn each_kind_dss_owns_is_purged_by_its_owning_service() {
    use RegisteredEntityType::{Chat, Document, Project};
    let owner = Owner::Team(TEAM);
    let purged = vec![(ENTITY, owner.clone())];
    let cases = [
        (Document, [purged.clone(), vec![], vec![]]),
        (Chat, [vec![], purged.clone(), vec![]]),
        (Project, [vec![], vec![], purged]),
    ];
    for (kind, expected_calls) in cases {
        let services = Services::all_answering(OwnedPurgeOutcome::Purged);

        let result = services.state().purge(kind, ENTITY, &owner).await;

        assert!(matches!(result, Ok(OwnedPurgeOutcome::Purged)));
        assert_eq!(services.calls(), expected_calls);
    }
}

#[tokio::test]
async fn refusal_or_failure_is_not_an_acknowledged_purge() {
    use RegisteredEntityType::{AgentSession, Chat, Project};
    let owner = Owner::Team(TEAM);
    let services = Services {
        projects: FakePurger::failing(),
        ..Services::all_answering(OwnedPurgeOutcome::OwnedElsewhere)
    };
    let state = services.state();

    assert!(matches!(
        state.purge(AgentSession, ENTITY, &owner).await,
        Err(PurgeError::Unsupported)
    ));
    assert_eq!(services.calls(), [vec![], vec![], vec![]]);
    assert!(matches!(
        state.purge(Chat, ENTITY, &owner).await,
        Ok(OwnedPurgeOutcome::OwnedElsewhere)
    ));
    assert!(matches!(
        state.purge(Project, ENTITY, &owner).await,
        Err(PurgeError::Failed)
    ));
}
