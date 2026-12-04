//! Committed changes publish id-only hints; paging walks the vault by name.
use super::*;
use std::sync::Mutex;

#[derive(Default)]
struct RecordedChanges(Mutex<Vec<VaultChange>>);
impl VaultChangeSink for RecordedChanges {
    fn publish(&self, change: VaultChange) {
        self.0.lock().expect("fixture lock").push(change);
    }
}
impl RecordedChanges {
    fn take(&self) -> Vec<VaultChange> {
        std::mem::take(&mut *self.0.lock().expect("fixture lock"))
    }
}

fn write(name: &str) -> WriteItem {
    WriteItem {
        private: false,
        operation_id: Uuid::now_v7(),
        name: name.into(),
        kind: ItemKind::Login,
        url: None,
        folder_id: None,
        favorite: false,
        expected_version: None,
        values: SecretValues {
            username: SecretString("login".into()),
            password: SecretString("sensitive-test-marker".into()),
            notes: SecretString(String::new()),
            fields: vec![],
        },
    }
}

#[tokio::test]
async fn committed_changes_publish_their_ids_and_failures_publish_nothing() {
    let repository = Arc::new(FakeRepository::new());
    let changes = Arc::new(RecordedChanges::default());
    let service = PasswordService {
        repository: repository.clone(),
        provider: Arc::new(FakeProvider::new()),
        availability: Arc::new(FakeAvailability),
        setup: Arc::new(NoSetup),
        changes: changes.clone(),
    };
    let owner = Actor {
        user_id: MacroUserIdStr::parse_from_str("macro|owner@example.test")
            .expect("valid fixture")
            .into_owned(),
    };
    let team = TeamId(Uuid::from_u128(1));
    repository
        .memberships
        .lock()
        .expect("fixture lock")
        .insert(owner.user_id.to_string(), vec![team]);

    let created = service
        .create(&owner, team, write("Work login"))
        .await
        .expect("create");
    let item = created.metadata.id;
    assert_eq!(changes.take(), [VaultChange::item(team, item)]);

    service
        .share(
            &owner,
            team,
            item,
            vec![Grant {
                kind: GranteeKind::Team,
                id: team.0.to_string(),
                permission: Permission::View,
            }],
        )
        .await
        .expect("share");
    assert_eq!(changes.take(), [VaultChange::item(team, item)]);

    // A refused change publishes nothing.
    let stale = service
        .patch(
            &owner,
            team,
            item,
            PatchItem {
                name: "Renamed".into(),
                kind: ItemKind::Login,
                url: None,
                folder_id: None,
                favorite: false,
                expected_version: created.metadata.version + 1,
            },
        )
        .await;
    assert!(matches!(stale, Err(Error::Conflict)));
    assert!(changes.take().is_empty());

    // A private star is no team change.
    service
        .set_favorite(&owner, team, item, true)
        .await
        .expect("star");
    assert!(changes.take().is_empty());

    let folder_id = Uuid::now_v7();
    let folder = service
        .create_folder(&owner, team, Some(folder_id), "Work".into(), None)
        .await
        .expect("folder");
    assert_eq!(folder.id, folder_id);
    assert_eq!(changes.take(), [VaultChange::folder(team, folder_id)]);
    // A client id that is no UUIDv7 is refused.
    assert!(matches!(
        service
            .create_folder(&owner, team, Some(Uuid::from_u128(9)), "Work".into(), None)
            .await,
        Err(Error::Invalid)
    ));
    assert!(changes.take().is_empty());

    service
        .delete_folder(&owner, team, folder_id)
        .await
        .expect("delete folder");
    assert_eq!(
        changes.take(),
        [VaultChange::Folders {
            team,
            folders: vec![folder_id],
        }]
    );

    service.delete(&owner, team, item).await.expect("delete");
    assert_eq!(changes.take(), [VaultChange::item(team, item)]);
}

#[tokio::test]
async fn pages_walk_the_vault_by_name_and_refuse_a_cursor_from_another_search() {
    let repository = Arc::new(FakeRepository::new());
    let service = PasswordService {
        repository: repository.clone(),
        provider: Arc::new(FakeProvider::new()),
        availability: Arc::new(FakeAvailability),
        setup: Arc::new(NoSetup),
        changes: Arc::new(crate::domain::ports::NoVaultChanges),
    };
    let owner = Actor {
        user_id: MacroUserIdStr::parse_from_str("macro|owner@example.test")
            .expect("valid fixture")
            .into_owned(),
    };
    let team = TeamId(Uuid::from_u128(1));
    repository
        .memberships
        .lock()
        .expect("fixture lock")
        .insert(owner.user_id.to_string(), vec![team]);
    for name in ["Charlie", "alpha", "Bravo"] {
        service
            .create(&owner, team, write(name))
            .await
            .expect("create");
    }

    let first = service
        .list_page(
            &owner,
            team,
            ItemQuery {
                limit: 2,
                ..ItemQuery::default()
            },
        )
        .await
        .expect("first page");
    let names: Vec<_> = first
        .items
        .iter()
        .map(|item| item.view.metadata.name.as_str())
        .collect();
    assert_eq!(names, ["alpha", "Bravo"]);
    assert!(
        first
            .items
            .iter()
            .all(|item| item.creator_id == owner.user_id)
    );
    let cursor = first.next_cursor.expect("another page");
    // The cursor travels as opaque text and comes back the same.
    let cursor = ItemCursor::decode(&cursor.encode()).expect("round trip");

    let second = service
        .list_page(
            &owner,
            team,
            ItemQuery {
                limit: 2,
                cursor: Some(cursor.clone()),
                ..ItemQuery::default()
            },
        )
        .await
        .expect("second page");
    assert_eq!(second.items.len(), 1);
    assert_eq!(second.items[0].view.metadata.name, "Charlie");
    assert!(second.next_cursor.is_none());

    // A name-order cursor cannot resume a search, and a limit must be 1..=500.
    for query in [
        ItemQuery {
            search: "alpha".into(),
            limit: 2,
            cursor: Some(cursor),
            ..ItemQuery::default()
        },
        ItemQuery {
            limit: 0,
            ..ItemQuery::default()
        },
        ItemQuery {
            limit: 501,
            ..ItemQuery::default()
        },
    ] {
        assert!(matches!(
            service.list_page(&owner, team, query).await,
            Err(Error::Invalid)
        ));
    }
    assert!(matches!(
        ItemCursor::decode("not a cursor"),
        Err(Error::Invalid)
    ));
}
