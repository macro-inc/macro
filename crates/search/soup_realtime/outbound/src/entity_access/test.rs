use std::sync::{Arc, Mutex};

use {entity_access_core::models::AccessError, entity_access_core::models::EntityAudience};
use macro_user_id::user_id::MacroUserIdStr;

use super::*;

/// Each lookup's entity type and ids, in call order.
type LookupCalls = Arc<Mutex<Vec<(EntityType, Vec<String>)>>>;

#[derive(Clone)]
struct RecordingLookup {
    calls: LookupCalls,
    users: Vec<MacroUserIdStr<'static>>,
}

impl EntityAudienceLookup for RecordingLookup {
    async fn get_entity_audiences(
        &self,
        entity_type: EntityType,
        entity_ids: &[&str],
    ) -> Result<Vec<EntityAudience>, AccessError> {
        let entity_ids = entity_ids
            .iter()
            .map(|entity_id| entity_id.to_string())
            .collect::<Vec<_>>();
        self.calls
            .lock()
            .expect("calls lock")
            .push((entity_type, entity_ids.clone()));
        Ok(vec![EntityAudience {
            entity_ids,
            users: self.users.clone(),
        }])
    }

    async fn get_current_channel_users(
        &self,
        channel_id: &str,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        self.calls
            .lock()
            .expect("calls lock")
            .push((EntityType::Channel, vec![channel_id.to_string()]));
        Ok(self.users.clone())
    }

    async fn get_current_entity_users(
        &self,
        entity_type: EntityType,
        entity_id: &str,
    ) -> Result<Vec<MacroUserIdStr<'static>>, AccessError> {
        self.calls
            .lock()
            .expect("calls lock")
            .push((entity_type, vec![format!("now:{entity_id}")]));
        Ok(self.users.clone())
    }
}

fn user(value: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(value.to_string()).expect("valid user id")
}

#[tokio::test]
async fn reads_an_entitys_current_accessors_from_the_lookup_now() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let users = vec![user("macro|one@example.com")];
    let adapter = EntityAccessExpander::new(RecordingLookup {
        calls: calls.clone(),
        users: users.clone(),
    });
    let channel_id = "00000000-0000-0000-0000-000000000004";
    let initiative_id = "00000000-0000-0000-0000-000000000005";

    for entity in [
        EntityType::Channel.with_entity_string(channel_id.to_string()),
        EntityType::Initiative.with_entity_string(initiative_id.to_string()),
    ] {
        let accessors = adapter
            .current_accessors(&entity)
            .await
            .expect("accessors are read");
        assert_eq!(accessors, users);
    }

    assert_eq!(
        *calls.lock().expect("calls lock"),
        vec![
            (EntityType::Channel, vec![format!("now:{channel_id}")]),
            (EntityType::Initiative, vec![format!("now:{initiative_id}")]),
        ]
    );
}

#[tokio::test]
async fn looks_up_each_entity_type_once_and_returns_its_shared_access() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let users = vec![user("macro|one@example.com"), user("macro|two@example.com")];
    let adapter = EntityAccessExpander::new(RecordingLookup {
        calls: calls.clone(),
        users: users.clone(),
    });
    let first_document =
        EntityType::Document.with_entity_string("00000000-0000-0000-0000-000000000001".to_string());
    let folder =
        EntityType::Project.with_entity_string("00000000-0000-0000-0000-000000000002".to_string());
    let second_document =
        EntityType::Document.with_entity_string("00000000-0000-0000-0000-000000000003".to_string());

    let shared_access = adapter
        .expand_user_access(&[
            first_document.clone(),
            folder.clone(),
            second_document.clone(),
        ])
        .await
        .expect("access expansion succeeds");

    assert_eq!(
        shared_access,
        vec![
            SharedAccess {
                entities: vec![first_document, second_document],
                users: users.clone(),
            },
            SharedAccess {
                entities: vec![folder],
                users,
            },
        ]
    );
    assert_eq!(
        calls.lock().expect("calls lock").as_slice(),
        &[
            (
                EntityType::Document,
                vec![
                    "00000000-0000-0000-0000-000000000001".to_string(),
                    "00000000-0000-0000-0000-000000000003".to_string(),
                ]
            ),
            (
                EntityType::Project,
                vec!["00000000-0000-0000-0000-000000000002".to_string()]
            ),
        ]
    );
}
