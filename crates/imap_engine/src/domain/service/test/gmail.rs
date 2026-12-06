//! Gmail: All Mail, Spam and Trash are scanned; label feeds are derived from labels.
use super::fake_server::{FakeMessage, FakeServer};
use super::sync_cost::fixture;
use super::*;
use crate::domain::inbound::ImapMailbox;
use crate::domain::service::sync::{gmail_projection, remote_organization_version};
use crate::domain::sync_core::ServerCaps;

const ALL_MAIL: &str = "[Gmail]/All Mail";

fn entry(id: &str, label: &str, role: FolderRole, physical: bool) -> CatalogFolder {
    CatalogFolder {
        folder: Folder {
            sync_enabled: true,
            id: id.into(),
            parent_id: None,
            name: id.into(),
            role,
            has_children: false,
            total_items: None,
        },
        path: if physical && label != "\\All" {
            id.into()
        } else {
            ALL_MAIL.into()
        },
        detected_role: Some(role),
        virtual_label: Some(label.into()),
        physical,
    }
}

fn gmail(entries: Vec<CatalogFolder>) -> Arc<FakeServer> {
    let server = FakeServer::new(ServerCaps {
        gmail: true,
        condstore: true,
        ..ServerCaps::default()
    });
    for entry in entries {
        server.add(entry);
    }
    server
}

fn message(labels: &[&str]) -> FakeMessage {
    let mut message = FakeMessage::numbered(2);
    message.labels = Some(labels.iter().map(|l| (*l).to_owned()).collect());
    message.native.message_id = Some("g:2a".into());
    message.native.thread_id = Some("g:30".into());
    message
}

fn live(state: &AccountState) -> Vec<&Location> {
    state
        .locations
        .iter()
        .filter(|l| l.vanished_at.is_none())
        .collect()
}

#[tokio::test]
async fn native_label_feeds_share_identity_and_inbox_removal_has_a_real_delta() {
    let f = fixture(gmail(vec![
        entry("all", "\\All", FolderRole::Archive, true),
        entry("inbox", "\\Inbox", FolderRole::Inbox, false),
        entry("project", "Project", FolderRole::Other, false),
    ]));
    f.server
        .with(|s| s.append(ALL_MAIL, message(&["\\Inbox", "Project"])));
    f.engine.sync_now(f.binding, SyncScope::All).await.unwrap();
    let state = f.repository.state.lock().unwrap().clone();
    assert_eq!(state.messages.len(), 1);
    assert_eq!(state.messages["g:2a"].folder_id, FolderId::from("inbox"));
    assert_eq!(state.messages["g:2a"].tags, vec!["Project"]);
    assert_eq!(live(&state).len(), 3);
    let checkpoint = changes(&state, &FolderId::from("inbox"), None)
        .unwrap()
        .position;
    f.server.with(|s| s.set_labels(ALL_MAIL, 1, &["Project"]));
    f.engine.sync_now(f.binding, SyncScope::All).await.unwrap();
    let state = f.repository.state.lock().unwrap().clone();
    assert_eq!(state.messages.len(), 1);
    assert_eq!(state.messages["g:2a"].folder_id, FolderId::from("all"));
    assert_eq!(
        changes(&state, &FolderId::from("inbox"), Some(&checkpoint))
            .unwrap()
            .removed,
        vec!["g:2a"]
    );
}

#[tokio::test]
async fn physical_trash_and_junk_exclude_virtual_inbox_until_restore_and_versions_track_labels() {
    let f = fixture(gmail(vec![
        entry("all", "\\All", FolderRole::Archive, true),
        entry("inbox", "\\Inbox", FolderRole::Inbox, false),
        entry("trash", "\\Trash", FolderRole::Trash, true),
        entry("junk", "\\Spam", FolderRole::Junk, true),
    ]));
    f.server
        .with(|s| s.append(ALL_MAIL, message(&["\\Inbox", "Project"])));
    f.engine.sync_now(f.binding, SyncScope::All).await.unwrap();
    let mut state = f.repository.state.lock().unwrap().clone();
    let old = state.messages["g:2a"].version.clone();
    let mut receipt = state
        .locations
        .iter()
        .find(|l| l.folder_id == FolderId::from("all"))
        .unwrap()
        .clone();
    receipt.uid = Uid::new(77);
    receipt.uid_validity = UidValidity::new(20);
    receipt.folder_id = "trash".into();
    let remote = |labels: &[&str]| RemoteMessage {
        gmail_labels: Some(labels.iter().map(|l| (*l).to_owned()).collect()),
        uid: Uid::new(2).unwrap(),
        flags: Vec::new(),
        mime: Arc::from(&b"Subject: native\r\n\r\n"[..]),
        size: 80,
        received_at: Utc.timestamp_opt(1_700_000_000, 0).unwrap(),
        modseq: None,
        gmail_message_id: Some(42),
        native_message_id: Some("g:2a".into()),
        native_thread_id: Some("g:30".into()),
    };
    let trashed = remote(&["\\Trash", "Project"]);
    gmail_projection(&mut state, &MessageId::from("g:2a"), &trashed, &receipt).unwrap();
    assert_eq!(state.messages["g:2a"].folder_id, FolderId::from("trash"));
    assert_eq!(state.locations.len(), 1);
    assert_eq!(state.locations[0].uid, Uid::new(77));
    assert_eq!(state.locations[0].uid_validity, UidValidity::new(20));
    assert_ne!(state.messages["g:2a"].version, old);
    receipt.folder_id = "all".into();
    receipt.uid = Uid::new(88);
    receipt.uid_validity = UidValidity::new(30);
    let inbox = remote(&["\\Inbox", "Project"]);
    gmail_projection(&mut state, &MessageId::from("g:2a"), &inbox, &receipt).unwrap();
    assert_eq!(state.messages["g:2a"].folder_id, FolderId::from("inbox"));
    assert!(
        state
            .locations
            .iter()
            .all(|l| l.uid == Uid::new(88) && l.uid_validity == UidValidity::new(30))
    );
    let mut custom = inbox.clone();
    custom.gmail_labels = Some(vec!["\\Inbox".into(), "Another".into()]);
    assert_ne!(
        remote_organization_version("inbox", &inbox).unwrap(),
        remote_organization_version("inbox", &custom).unwrap()
    );
}

#[tokio::test]
async fn excluding_all_mail_and_a_custom_feed_cannot_freeze_inbox_receive_or_archive() {
    let mut all = entry("all", "\\All", FolderRole::Archive, true);
    all.folder.sync_enabled = false;
    let mut project = entry("project", "Project", FolderRole::Other, false);
    project.folder.sync_enabled = false;
    let f = fixture(gmail(vec![
        all,
        entry("inbox", "\\Inbox", FolderRole::Inbox, false),
        project,
    ]));
    f.server
        .with(|s| s.append(ALL_MAIL, message(&["\\Inbox", "Project"])));
    f.engine.sync_now(f.binding, SyncScope::All).await.unwrap();
    let state = f.repository.state.lock().unwrap().clone();
    assert_eq!(state.messages["g:2a"].folder_id, FolderId::from("inbox"));
    assert!(!state.folders["all"].folder.sync_enabled);
    let checkpoint = changes(&state, &FolderId::from("inbox"), None)
        .unwrap()
        .position;
    f.server.with(|s| s.set_labels(ALL_MAIL, 1, &["Project"]));
    f.engine.sync_now(f.binding, SyncScope::All).await.unwrap();
    let state = f.repository.state.lock().unwrap().clone();
    assert_eq!(state.messages["g:2a"].folder_id, FolderId::from("all"));
    assert_eq!(
        changes(&state, &FolderId::from("inbox"), Some(&checkpoint))
            .unwrap()
            .removed,
        vec!["g:2a"]
    );
    assert!(!state.folders["all"].folder.sync_enabled);
    assert!(state.folders["all"].monitored);
}
