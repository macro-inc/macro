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

    // A move changes the folder alone, under the item lease, and publishes.
    let moved = service
        .move_item(
            &owner,
            team,
            item,
            Some(folder_id),
            created.metadata.version,
        )
        .await
        .expect("move");
    assert_eq!(moved.metadata.folder_id, Some(folder_id));
    assert_eq!(moved.metadata.name, "Work login");
    assert_eq!(changes.take(), [VaultChange::item(team, item)]);
    assert!(matches!(
        service
            .move_item(&owner, team, item, None, created.metadata.version + 1)
            .await,
        Err(Error::Conflict)
    ));
    assert!(changes.take().is_empty());

    service
        .delete_folder(&owner, team, folder_id)
        .await
        .expect("delete folder");
    // The folder goes, and the item filed in it changes too.
    assert_eq!(
        changes.take(),
        [
            VaultChange::Folders {
                team,
                folders: vec![folder_id],
            },
            VaultChange::item(team, item),
        ]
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

#[tokio::test]
async fn a_change_that_commits_publishes_even_when_a_later_step_fails() {
    let repository = Arc::new(FakeRepository::new());
    let provider = Arc::new(FakeProvider::new());
    let changes = Arc::new(RecordedChanges::default());
    let service = PasswordService {
        repository: repository.clone(),
        provider: provider.clone(),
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
    let item = service
        .create(&owner, team, write("Work login"))
        .await
        .expect("create")
        .metadata
        .id;
    changes.take();

    // The deletion tombstone commits; erasing the values then fails.
    provider.fail_delete.store(true, Ordering::SeqCst);
    assert!(service.delete(&owner, team, item).await.is_err());
    assert_eq!(changes.take(), [VaultChange::item(team, item)]);
}

#[tokio::test]
async fn a_page_holds_only_visible_items_before_its_limit() {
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
    let member = Actor {
        user_id: MacroUserIdStr::parse_from_str("macro|member@example.test")
            .expect("valid fixture")
            .into_owned(),
    };
    let team = TeamId(Uuid::from_u128(1));
    for actor in [&owner, &member] {
        repository
            .memberships
            .lock()
            .expect("fixture lock")
            .insert(actor.user_id.to_string(), vec![team]);
    }
    // The owner's private Alpha sorts first but is hidden from the member.
    service
        .create(
            &owner,
            team,
            WriteItem {
                private: true,
                ..write("Alpha")
            },
        )
        .await
        .expect("private");
    service
        .create(&member, team, write("Bravo"))
        .await
        .expect("member's own");

    let page = service
        .list_page(
            &member,
            team,
            ItemQuery {
                limit: 1,
                ..ItemQuery::default()
            },
        )
        .await
        .expect("page");
    let names: Vec<_> = page
        .items
        .iter()
        .map(|item| item.view.metadata.name.as_str())
        .collect();
    assert_eq!(names, ["Bravo"]);
    assert!(page.next_cursor.is_none());
}

#[test]
fn the_largest_cursors_still_decode() {
    // Control characters are the costliest JSON escapes (six bytes each).
    let worst: String = std::iter::repeat_n('\u{1}', 200).collect();
    for cursor in [
        ItemCursor::Name {
            name: worst.clone(),
            id: Uuid::max(),
        },
        ItemCursor::Search {
            search: worst.clone(),
            contains: true,
            likeness: 0.123_456_79,
            closeness: 0.987_654_3,
            id: Uuid::max(),
        },
    ] {
        let text = cursor.encode();
        assert!(text.len() <= MAX_CURSOR_BYTES, "{} bytes", text.len());
        assert_eq!(ItemCursor::decode(&text).expect("decodes"), cursor);
    }
}

#[tokio::test]
async fn folders_an_import_ensured_are_announced_when_a_later_folder_fails() {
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
    let import = Uuid::now_v7();
    let batch: ImportBatch = serde_json::from_value(serde_json::json!({
        "format": "bitwarden_json", "target": {"kind": "new", "name": "Imported"},
        "private": false,
        "folders": [{"key": "a", "name": "Parent"}, {"key": "b", "name": "Child", "parentKey": "a"}],
        "items": []
    }))
    .expect("batch");
    let target = crate::domain::service::import::derive_v7(import, "target", "");
    let parent = crate::domain::service::import::derive_v7(import, "folder", "a");
    let child = crate::domain::service::import::derive_v7(import, "folder", "b");
    *repository.fail_ensure_folder.lock().expect("fixture lock") = Some(child);

    assert!(
        service
            .import_batch(&owner, team, import, batch)
            .await
            .is_err()
    );
    assert_eq!(
        changes.take(),
        [VaultChange::Folders {
            team,
            folders: vec![target, parent],
        }]
    );
}

#[tokio::test]
async fn a_move_under_a_pending_write_wins_like_any_later_metadata_edit() {
    let repository = Arc::new(FakeRepository::new());
    let provider = Arc::new(FakeProvider::new());
    let service = PasswordService {
        repository: repository.clone(),
        provider: provider.clone(),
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
    let item = service
        .create(&owner, team, write("Work login"))
        .await
        .expect("create")
        .metadata
        .id;
    let folder = service
        .create_folder(&owner, team, Some(Uuid::now_v7()), "Work".into(), None)
        .await
        .expect("folder");

    // A save whose response was lost: new values and name staged and written,
    // not reconciled.
    let operation = Uuid::now_v7();
    let mut saved = repository.get(team, item).await.expect("stored");
    saved.metadata.name = "Delayed name".into();
    saved.metadata.version = 2;
    repository
        .stage(operation, &saved, &owner.user_id)
        .await
        .expect("stage");
    provider
        .write(team, item, 1, operation, &write("Delayed name").values)
        .await
        .expect("provider write");

    // A move is a metadata edit, like the REST PATCH: it reads no value and
    // needs no provider, and it commits at the version the viewer saw.
    provider.reads.store(0, Ordering::SeqCst);
    let moved = service
        .move_item(&owner, team, item, Some(folder.id), 1)
        .await
        .expect("move under the pending write");
    assert_eq!(moved.metadata.folder_id, Some(folder.id));
    assert_eq!(provider.reads.load(Ordering::SeqCst), 0);

    // The next authorized disclosure reconciles: the delayed values land at
    // version 2, and the later edit (the move) keeps its metadata, as a later
    // PATCH does (`delayed_write_recovery_preserves_later_grant_revocation_and_metadata_edits`).
    service
        .reveal(&owner, team, item, None, false)
        .await
        .expect("reveal reconciles");
    let committed = repository.get(team, item).await.expect("reconciled");
    assert_eq!(committed.metadata.version, 2);
    assert_eq!(committed.metadata.folder_id, Some(folder.id));
    assert_eq!(committed.metadata.name, "Work login");
}
