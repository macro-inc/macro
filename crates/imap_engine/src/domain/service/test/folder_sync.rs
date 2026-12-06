//! Driver tests over the fake server and the in-memory index.
use super::fake_server::{FakeMessage, FakeServer};
use super::*;
use crate::domain::inbound::ImapCommands;
use crate::domain::sync_core::{FETCH_BATCH_SIZE, ServerCaps, VANISHED_WINDOW};

/// More passes than any test needs to complete a sync.
const SETTLE_ROUNDS: usize = 200;

const PLAIN: ServerCaps = ServerCaps {
    condstore: false,
    objectid: false,
    gmail: false,
    uidplus: false,
};
const CONDSTORE: ServerCaps = ServerCaps {
    condstore: true,
    ..PLAIN
};

struct Rig {
    server: Arc<FakeServer>,
    engine: Engine,
    repository: Arc<MemoryRepository>,
    binding: Binding,
    now: std::sync::Mutex<DateTime<Utc>>,
}

impl Rig {
    fn new(server: Arc<FakeServer>) -> Self {
        Self::limited(
            server,
            crate::domain::service::folder_sync::SyncLimits::default(),
        )
    }
    fn limited(
        server: Arc<FakeServer>,
        limits: crate::domain::service::folder_sync::SyncLimits,
    ) -> Self {
        let repository = Arc::new(MemoryRepository::default());
        let engine = Engine::new_for_test(
            crate::domain::service::VerificationScopeKey::derive("synthetic-test-auth-key")
                .unwrap(),
            repository.clone(),
            Arc::new(TestCipher),
            Arc::new(server.clone()),
            tokio_util::task::TaskTracker::new(),
            tokio_util::sync::CancellationToken::new(),
        )
        .with_sync_limits(limits);
        Self {
            server,
            engine,
            repository,
            binding: Binding {
                link_id: Uuid::now_v7(),
                sync_generation: SyncGeneration::new(1),
                grant_generation: GrantGeneration::new(1),
            },
            now: std::sync::Mutex::new(Utc.timestamp_opt(1_800_000_000, 0).unwrap()),
        }
    }
    /// The same index and server under other limits.
    fn relimit(self, limits: crate::domain::service::folder_sync::SyncLimits) -> Self {
        Self {
            engine: self.engine.with_sync_limits(limits),
            ..self
        }
    }
    /// Run one pass `minutes` after the previous one, and return its transcript.
    async fn pass_after(&self, minutes: i64, scope: SyncScope) -> Vec<String> {
        let now = {
            let mut now = self.now.lock().unwrap();
            *now += Duration::minutes(minutes);
            *now
        };
        self.server.transcript();
        self.engine.sync_at(self.binding, scope, now).await.unwrap();
        self.server.transcript()
    }
    async fn pass(&self) -> Vec<String> {
        self.pass_after(1, SyncScope::All).await
    }
    /// One pass a minute later, returning whether it completed and its transcript.
    async fn outcome(
        &self,
    ) -> (
        crate::domain::service::folder_sync::PassOutcome,
        Vec<String>,
    ) {
        let now = {
            let mut now = self.now.lock().unwrap();
            *now += Duration::minutes(1);
            *now
        };
        self.server.transcript();
        let outcome = self
            .engine
            .sync_outcome_at(self.binding, SyncScope::All, now)
            .await
            .unwrap();
        (outcome, self.server.transcript())
    }
    /// Passes until one completes; a pass that never completes fails the test
    /// instead of hanging it.
    async fn settle(&self) {
        for _ in 0..SETTLE_ROUNDS {
            if self.outcome().await.0 != crate::domain::service::folder_sync::PassOutcome::Yielded {
                return;
            }
        }
        panic!("still yielding after {SETTLE_ROUNDS} passes");
    }
    fn state(&self) -> AccountState {
        self.repository.state.lock().unwrap().clone()
    }
    /// Live message id at a folder UID.
    fn id_at(&self, folder: &str, uid: u32) -> Option<MessageId> {
        self.state()
            .locations
            .iter()
            .find(|l| {
                l.folder_id == FolderId::from(folder)
                    && l.uid == Uid::new(uid)
                    && l.vanished_at.is_none()
            })
            .map(|l| l.message_id.clone())
    }
    fn live(&self, folder: &str) -> Vec<u32> {
        let mut uids = self
            .state()
            .locations
            .iter()
            .filter(|l| l.folder_id == FolderId::from(folder) && l.vanished_at.is_none())
            .filter_map(|l| l.uid.map(Uid::get))
            .collect::<Vec<_>>();
        uids.sort();
        uids
    }
}

fn inbox(caps: ServerCaps, messages: u32) -> Arc<FakeServer> {
    let server = FakeServer::new(caps).folder("inbox", "INBOX", FolderRole::Inbox);
    server.with(|s| {
        for n in 1..=messages {
            s.append("INBOX", FakeMessage::numbered(n));
        }
    });
    server
}

fn fetches(transcript: &[String]) -> Vec<&String> {
    transcript
        .iter()
        .filter(|c| c.starts_with("UID FETCH"))
        .collect()
}

#[tokio::test]
async fn an_unchanged_folder_costs_one_status_and_no_select() {
    let rig = Rig::new(inbox(PLAIN, 3));
    rig.pass().await;
    assert_eq!(rig.pass().await, ["LIST", "STATUS INBOX", "LOGOUT"]);
}

#[tokio::test]
async fn a_first_sync_scans_every_message_in_windows_and_fetches_headers_for_them() {
    let rig = Rig::new(inbox(PLAIN, 3));
    let transcript = rig.pass().await;
    assert_eq!(
        transcript,
        [
            "LIST",
            "STATUS INBOX",
            "SELECT INBOX",
            "UID FETCH 1:3",
            "UID FETCH 1,2,3 HEADERS",
            "LOGOUT"
        ]
    );
    assert_eq!(rig.live("inbox"), [1, 2, 3]);
    assert_eq!(rig.state().messages.len(), 3);
}

#[tokio::test]
async fn new_mail_only_fetches_from_the_stored_uidnext() {
    let rig = Rig::new(inbox(PLAIN, 2));
    rig.pass().await;
    rig.server
        .with(|s| s.append("INBOX", FakeMessage::numbered(3)));
    assert_eq!(
        rig.pass().await,
        [
            "LIST",
            "STATUS INBOX",
            "SELECT INBOX",
            "UID FETCH 3:3 HEADERS",
            "LOGOUT"
        ]
    );
    assert_eq!(rig.live("inbox"), [1, 2, 3]);
}

#[tokio::test]
async fn a_condstore_flag_change_is_one_changedsince_fetch() {
    let rig = Rig::new(inbox(CONDSTORE, 2));
    rig.pass().await;
    let modseq = rig.server.with(|s| {
        let modseq = s.folders["INBOX"].highest_modseq;
        s.set_flags("INBOX", 1, &["\\Seen"]);
        modseq
    });
    let transcript = rig.pass().await;
    assert_eq!(
        transcript,
        [
            "LIST".to_owned(),
            "STATUS INBOX".to_owned(),
            "SELECT INBOX".to_owned(),
            format!("UID FETCH 1:2 CHANGEDSINCE {modseq}"),
            "LOGOUT".to_owned()
        ]
    );
    let id = rig.id_at("inbox", 1).unwrap();
    assert_eq!(rig.state().messages[&id].flags, ["\\Seen"]);
    let journal = &rig.state().folders["inbox"].journal;
    assert!(journal.iter().any(|c| c.id == id && !c.removed));
}

#[tokio::test]
async fn dollar_keywords_are_the_servers_flags_not_tags() {
    let rig = Rig::new(inbox(CONDSTORE, 1));
    rig.pass().await;
    rig.server.with(|s| {
        s.set_flags(
            "INBOX",
            1,
            &[
                "\\Seen",
                "$HasAttachment",
                "$X-ME-Annot-2",
                "$IsTrusted",
                "hello",
            ],
        )
    });
    rig.pass().await;
    let id = rig.id_at("inbox", 1).unwrap();
    let message = &rig.state().messages[&id];
    assert_eq!(message.tags, ["hello"]);
    assert!(message.flags.iter().any(|flag| flag == "$HasAttachment"));
}

#[tokio::test]
async fn a_flag_change_without_condstore_waits_for_the_full_scan_timer() {
    let rig = Rig::new(inbox(PLAIN, 2));
    rig.pass().await;
    rig.server.with(|s| s.set_flags("INBOX", 2, &["\\Flagged"]));
    assert_eq!(
        rig.pass_after(5, SyncScope::All).await,
        ["LIST", "STATUS INBOX", "LOGOUT"]
    );
    let id = rig.id_at("inbox", 2).unwrap();
    assert!(rig.state().messages[&id].flags.is_empty());
    let transcript = rig.pass_after(40, SyncScope::All).await;
    assert_eq!(fetches(&transcript), ["UID FETCH 1:2"]);
    assert_eq!(rig.state().messages[&id].flags, ["\\Flagged"]);
}

#[tokio::test]
async fn the_full_scan_timer_is_jittered_within_twenty_percent() {
    let rig = Rig::new(inbox(PLAIN, 1));
    rig.pass().await;
    let folder = &rig.state().folders["inbox"];
    let done = folder.last_full_sync.unwrap();
    let due = folder.full_sync_due.unwrap() - done;
    assert!(
        due >= Duration::minutes(24) && due <= Duration::minutes(36),
        "{due}"
    );
}

#[tokio::test]
async fn a_deletion_is_found_by_a_windowed_scan_that_never_holds_more_than_a_window() {
    let rig = Rig::new(inbox(PLAIN, 2_500));
    rig.pass().await;
    rig.server.with(|s| {
        s.expunge("INBOX", 1_700);
    });
    let transcript = rig.pass().await;
    assert_eq!(
        fetches(&transcript),
        [
            "UID FETCH 1:1000",
            "UID FETCH 1001:2000",
            "UID FETCH 2001:2500"
        ]
    );
    assert!(!rig.live("inbox").contains(&1_700));
    assert_eq!(rig.live("inbox").len(), 2_499);
    assert!(rig.repository.largest_range_read() <= FETCH_BATCH_SIZE as usize);
    let removed = rig.state().folders["inbox"]
        .journal
        .iter()
        .filter(|c| c.removed)
        .count();
    assert_eq!(removed, 1);
}

#[tokio::test]
async fn a_uidvalidity_change_rebuilds_only_that_folder_and_keeps_identities() {
    let server = inbox(PLAIN, 2).folder("archive", "Archive", FolderRole::Archive);
    server.with(|s| {
        s.append("Archive", FakeMessage::numbered(10));
    });
    let rig = Rig::new(server);
    rig.pass().await;
    let before = (
        rig.id_at("inbox", 1).unwrap(),
        rig.id_at("inbox", 2).unwrap(),
    );
    rig.server.with(|s| s.recreate("INBOX"));
    let transcript = rig.pass().await;
    assert!(!transcript.contains(&"SELECT Archive".to_owned()));
    assert_eq!(
        rig.state().folders["inbox"].uid_validity,
        UidValidity::new(2)
    );
    assert_eq!(
        (
            rig.id_at("inbox", 1).unwrap(),
            rig.id_at("inbox", 2).unwrap()
        ),
        before
    );
}

#[tokio::test]
async fn idle_on_the_inbox_runs_only_the_inbox_pass() {
    let server = inbox(PLAIN, 1).folder("archive", "Archive", FolderRole::Archive);
    let rig = Rig::new(server);
    rig.pass().await;
    let transcript = rig
        .pass_after(
            1,
            SyncScope::Folders {
                ids: vec!["inbox".into()],
            },
        )
        .await;
    assert_eq!(transcript, ["LIST", "STATUS INBOX", "LOGOUT"]);
}

mod moves {
    use super::*;

    fn two_folders(caps: ServerCaps) -> Arc<FakeServer> {
        inbox(caps, 2).folder("archive", "Archive", FolderRole::Archive)
    }

    #[tokio::test]
    async fn another_clients_move_seen_in_one_pass_keeps_the_id() {
        let rig = Rig::new(two_folders(PLAIN));
        rig.pass().await;
        let id = rig.id_at("inbox", 1).unwrap();
        let uid = rig.server.with(|s| s.move_message("INBOX", 1, "Archive"));
        rig.pass().await;
        assert_eq!(rig.id_at("archive", uid), Some(id.clone()));
        assert_eq!(rig.id_at("inbox", 1), None);
        assert_eq!(
            rig.state().messages[&id].folder_id,
            FolderId::from("archive")
        );
    }

    #[tokio::test]
    async fn a_move_whose_destination_syncs_in_a_later_pass_keeps_the_id() {
        let rig = Rig::new(two_folders(PLAIN));
        rig.pass().await;
        let id = rig.id_at("inbox", 1).unwrap();
        let uid = rig.server.with(|s| s.move_message("INBOX", 1, "Archive"));
        rig.pass_after(
            1,
            SyncScope::Folders {
                ids: vec!["inbox".into()],
            },
        )
        .await;
        assert!(
            rig.state().messages.contains_key(&id),
            "pending within the window"
        );
        rig.pass_after(4, SyncScope::All).await;
        assert_eq!(rig.id_at("archive", uid), Some(id));
    }

    #[tokio::test]
    async fn a_move_whose_destination_is_seen_first_relinks_to_the_older_id() {
        let rig = Rig::new(two_folders(PLAIN));
        rig.pass().await;
        let id = rig.id_at("inbox", 1).unwrap();
        let uid = rig.server.with(|s| s.move_message("INBOX", 1, "Archive"));
        rig.pass_after(
            1,
            SyncScope::Folders {
                ids: vec!["archive".into()],
            },
        )
        .await;
        let fresh = rig.id_at("archive", uid).unwrap();
        assert_ne!(fresh, id);
        rig.pass_after(3, SyncScope::All).await;
        assert_eq!(rig.id_at("archive", uid), Some(id.clone()));
        let state = rig.state();
        assert!(!state.messages.contains_key(&fresh));
        let archive = &state.folders["archive"].journal;
        assert!(archive.iter().any(|c| c.id == fresh && c.removed));
        assert!(archive.iter().any(|c| c.id == id && !c.removed));
    }

    #[tokio::test]
    async fn a_move_to_an_unsynced_folder_is_a_deletion_after_the_window() {
        let rig = Rig::new(inbox(PLAIN, 1));
        rig.pass().await;
        let id = rig.id_at("inbox", 1).unwrap();
        // Moved somewhere Macro does not scan: from here it looks like an expunge.
        rig.server.with(|s| {
            s.expunge("INBOX", 1);
        });
        rig.pass().await;
        assert!(
            rig.state().messages.contains_key(&id),
            "kept inside the window"
        );
        assert!(
            rig.state().folders["inbox"]
                .journal
                .iter()
                .any(|c| c.id == id && c.removed)
        );
        rig.pass_after(VANISHED_WINDOW.num_minutes() + 1, SyncScope::All)
            .await;
        assert!(rig.state().messages.is_empty());
        assert!(rig.state().locations.is_empty());
    }

    #[tokio::test]
    async fn a_copy_never_takes_the_source_id() {
        let rig = Rig::new(two_folders(PLAIN));
        rig.pass().await;
        let id = rig.id_at("inbox", 1).unwrap();
        let uid = rig.server.with(|s| {
            let copy = s.folders["INBOX"].messages[&1].clone();
            s.append("Archive", copy)
        });
        rig.pass().await;
        assert_ne!(rig.id_at("archive", uid), Some(id.clone()));
        assert_eq!(rig.id_at("inbox", 1), Some(id));
    }

    #[tokio::test]
    async fn macros_own_move_with_copyuid_indexes_the_destination_directly() {
        let rig = Rig::new(two_folders(ServerCaps {
            uidplus: true,
            ..PLAIN
        }));
        rig.pass().await;
        let id = rig.id_at("inbox", 1).unwrap();
        rig.engine
            .apply(
                rig.binding,
                OperationClass::Interactive,
                &MessageId::from(id.as_str()),
                ActionRequest {
                    action: email_api_client::domain::models::MessageAction::MoveToFolder(
                        email_api_client::domain::models::ProviderId::new("archive").unwrap(),
                    ),
                    expected_version: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(rig.id_at("archive", 1), Some(id.clone()));
        rig.repository.fingerprint_calls.lock().unwrap().clear();
        rig.pass().await;
        // The destination UID is already indexed: no arrival, no identity lookup.
        assert!(rig.repository.fingerprint_calls.lock().unwrap().is_empty());
        assert_eq!(rig.id_at("archive", 1), Some(id));
        assert_eq!(rig.state().messages.len(), 2);
    }

    #[tokio::test]
    async fn objectid_and_gmail_ids_carry_identity_without_fingerprints() {
        let server = two_folders(ServerCaps {
            objectid: true,
            ..PLAIN
        });
        server.with(|s| {
            for (uid, message) in s.folders.get_mut("INBOX").unwrap().messages.iter_mut() {
                message.native.message_id = Some(format!("o:email{uid}"));
                message.header = b"Subject: identical\r\n\r\n".to_vec();
            }
        });
        let rig = Rig::new(server);
        rig.pass().await;
        assert_eq!(
            rig.id_at("inbox", 1).as_ref().map(MessageId::as_str),
            Some("o:email1")
        );
        let uid = rig.server.with(|s| s.move_message("INBOX", 2, "Archive"));
        rig.pass_after(
            1,
            SyncScope::Folders {
                ids: vec!["archive".into()],
            },
        )
        .await;
        assert_eq!(
            rig.id_at("archive", uid).as_ref().map(MessageId::as_str),
            Some("o:email2")
        );
    }
}

mod during_a_pass {
    use super::*;

    #[tokio::test]
    async fn an_expunge_between_windows_behind_the_cursor_is_found_next_pass() {
        let rig = Rig::new(inbox(PLAIN, 1_500));
        rig.pass().await;
        rig.server.with(|s| s.expunge("INBOX", 1_400));
        rig.server.before("UID FETCH 1001:", |s| {
            s.expunge("INBOX", 5);
        });
        rig.pass().await;
        assert!(rig.live("inbox").contains(&5), "already compared this pass");
        assert!(!rig.live("inbox").contains(&1_400));
        rig.pass().await;
        assert!(!rig.live("inbox").contains(&5));
    }

    #[tokio::test]
    async fn an_arrival_at_or_above_the_select_uidnext_waits_for_the_next_pass() {
        let rig = Rig::new(inbox(PLAIN, 1_500));
        rig.pass().await;
        rig.server.with(|s| s.expunge("INBOX", 3));
        rig.server.before("UID FETCH 1:", |s| {
            s.append("INBOX", FakeMessage::numbered(9_000));
        });
        rig.pass().await;
        assert!(!rig.live("inbox").contains(&1_501));
        assert_eq!(
            rig.state().folders["inbox"].uid_next,
            UidNext::new(1_501),
            "SELECT-time counters"
        );
        let transcript = rig.pass().await;
        assert!(
            transcript.contains(&"UID FETCH 1501:1501 HEADERS".to_owned()),
            "{transcript:?}"
        );
        assert!(rig.live("inbox").contains(&1_501));
    }

    #[tokio::test]
    async fn a_flag_change_after_select_is_caught_by_the_next_changedsince() {
        let rig = Rig::new(inbox(CONDSTORE, 3));
        rig.pass().await;
        rig.server.with(|s| s.set_flags("INBOX", 1, &["\\Seen"]));
        rig.server
            .before("UID FETCH", |s| s.set_flags("INBOX", 2, &["\\Seen"]));
        rig.pass().await;
        rig.pass().await;
        let id = rig.id_at("inbox", 2).unwrap();
        assert_eq!(rig.state().messages[&id].flags, ["\\Seen"]);
    }

    #[tokio::test]
    async fn a_uid_gone_before_its_header_fetch_is_not_indexed() {
        let rig = Rig::new(inbox(PLAIN, 0));
        rig.server.with(|s| {
            s.append("INBOX", FakeMessage::numbered(1));
            s.append("INBOX", FakeMessage::numbered(2));
        });
        rig.server.before("UID FETCH 1,2 HEADERS", |s| {
            s.expunge("INBOX", 2);
        });
        rig.pass().await;
        assert_eq!(rig.live("inbox"), [1]);
    }

    #[tokio::test]
    async fn partial_and_unidentified_rows_never_become_deletions() {
        let rig = Rig::new(inbox(PLAIN, 3));
        rig.pass().await;
        rig.server.with(|s| {
            s.partial.insert(("INBOX".into(), 2));
            s.expunge("INBOX", 3);
        });
        rig.pass_after(40, SyncScope::All).await;
        assert_eq!(rig.live("inbox"), [1, 2]);
        rig.server.with(|s| {
            s.unidentified_rows = true;
            s.expunge("INBOX", 1);
        });
        rig.pass_after(40, SyncScope::All).await;
        assert_eq!(
            rig.live("inbox"),
            [1, 2],
            "a row without UID could be any of them"
        );
    }

    #[tokio::test]
    async fn a_move_whose_halves_land_mid_pass_keeps_the_id() {
        let rig = Rig::new(inbox(PLAIN, 2).folder("archive", "Archive", FolderRole::Archive));
        rig.pass().await;
        let id = rig.id_at("inbox", 2).unwrap();
        rig.server.with(|s| s.expunge("INBOX", 1));
        // INBOX is selected first (it shows a deletion); the move lands while it is scanned.
        rig.server.before("UID FETCH 1:2", |s| {
            s.move_message("INBOX", 2, "Archive");
        });
        rig.pass().await;
        rig.pass().await;
        assert_eq!(rig.id_at("archive", 1), Some(id));
    }

    #[tokio::test]
    async fn an_interrupted_rebuild_finishes_next_pass_with_the_same_ids() {
        let rig = Rig::new(inbox(PLAIN, 3));
        rig.pass().await;
        let before = (1..=3)
            .map(|uid| rig.id_at("inbox", uid).unwrap())
            .collect::<Vec<_>>();
        rig.server.with(|s| {
            s.recreate("INBOX");
            s.failures.push("UID FETCH 1,2,3 HEADERS".into());
        });
        let now = *rig.now.lock().unwrap();
        assert!(
            rig.engine
                .sync_at(rig.binding, SyncScope::All, now)
                .await
                .is_err()
        );
        rig.pass().await;
        assert_eq!(
            rig.state().folders["inbox"].uid_validity,
            UidValidity::new(2)
        );
        let after = (1..=3)
            .map(|uid| rig.id_at("inbox", uid).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(after, before);
    }

    #[tokio::test]
    async fn a_uidvalidity_change_between_status_and_select_rebuilds() {
        let rig = Rig::new(inbox(PLAIN, 2));
        rig.pass().await;
        let id = rig.id_at("inbox", 1).unwrap();
        rig.server
            .with(|s| s.append("INBOX", FakeMessage::numbered(3)));
        rig.server.before("SELECT INBOX", |s| s.recreate("INBOX"));
        rig.pass().await;
        assert_eq!(
            rig.state().folders["inbox"].uid_validity,
            UidValidity::new(2)
        );
        assert_eq!(rig.id_at("inbox", 1), Some(id));
        assert_eq!(rig.live("inbox"), [1, 2, 3]);
    }
}

#[tokio::test]
async fn an_oversized_header_is_an_unreadable_location_retried_by_full_scans() {
    let rig = Rig::new(inbox(PLAIN, 2));
    rig.server.with(|s| {
        s.oversized.insert(("INBOX".into(), 2));
    });
    rig.pass().await;
    assert_eq!(rig.live("inbox"), [1]);
    assert_eq!(rig.state().unreadable_messages, 1);
    rig.server.with(|s| {
        s.oversized.clear();
    });
    rig.pass_after(40, SyncScope::All).await;
    assert_eq!(rig.live("inbox"), [1, 2]);
    assert_eq!(rig.state().unreadable_messages, 0);
}

pub(crate) fn gmail_server() -> Arc<FakeServer> {
    let gmail = ServerCaps {
        gmail: true,
        condstore: true,
        ..PLAIN
    };
    let server = FakeServer::new(gmail);
    let all = CatalogFolder {
        folder: Folder {
            sync_enabled: true,
            id: "all".into(),
            parent_id: None,
            name: "All Mail".into(),
            role: FolderRole::Archive,
            has_children: false,
            total_items: None,
        },
        path: "[Gmail]/All Mail".into(),
        detected_role: Some(FolderRole::Archive),
        virtual_label: Some("\\All".into()),
        physical: true,
    };
    let inbox_feed = CatalogFolder {
        folder: Folder {
            id: "inbox".into(),
            name: "INBOX".into(),
            role: FolderRole::Inbox,
            ..all.folder.clone()
        },
        virtual_label: Some("\\Inbox".into()),
        detected_role: Some(FolderRole::Inbox),
        physical: false,
        ..all.clone()
    };
    server.add(all).add(inbox_feed);
    server.with(|s| {
        let mut message = FakeMessage::numbered(1);
        message.labels = Some(vec!["\\Inbox".into()]);
        message.native.message_id = Some("g:a1".into());
        s.append("[Gmail]/All Mail", message);
    });
    server
}

#[tokio::test]
async fn gmail_all_mail_labels_project_into_feeds() {
    let rig = Rig::new(gmail_server());
    rig.pass().await;
    assert_eq!(
        rig.id_at("inbox", 1).as_ref().map(MessageId::as_str),
        Some("g:a1")
    );
    assert_eq!(
        rig.state().folders["inbox"].uid_validity,
        UidValidity::new(1),
        "a feed shares All Mail's epoch"
    );
    rig.server
        .with(|s| s.set_labels("[Gmail]/All Mail", 1, &[]));
    rig.pass().await;
    assert_eq!(rig.id_at("inbox", 1), None);
    assert_eq!(
        rig.id_at("all", 1).as_ref().map(MessageId::as_str),
        Some("g:a1")
    );
    assert!(
        rig.state().folders["inbox"]
            .journal
            .iter()
            .any(|c| c.removed)
    );
}

#[tokio::test]
async fn an_all_mail_uidvalidity_change_moves_its_feeds_to_the_new_epoch() {
    let rig = Rig::new(gmail_server());
    rig.pass().await;
    rig.server.with(|s| s.recreate("[Gmail]/All Mail"));
    rig.pass().await;
    let state = rig.state();
    assert_eq!(state.folders["inbox"].uid_validity, UidValidity::new(2));
    let live = state
        .locations
        .iter()
        .filter(|l| l.folder_id == FolderId::from("inbox") && l.vanished_at.is_none())
        .collect::<Vec<_>>();
    assert_eq!(live.len(), 1);
    assert_eq!(
        (live[0].uid_validity, live[0].message_id.as_str()),
        (UidValidity::new(2), "g:a1")
    );
}

/// Audit findings: bounded progress, wake intent, repairs, Gmail feeds, identity.
mod audit {
    use super::*;
    use crate::domain::sync_core::{FOLDER_WINDOW_BUDGET, WINDOW_ROW_LIMIT};

    #[tokio::test]
    async fn a_folder_beyond_its_window_budget_resumes_from_its_cursor_without_starving_others() {
        let count = FOLDER_WINDOW_BUDGET * 1000 + 500;
        let server = inbox(PLAIN, count).folder("archive", "Archive", FolderRole::Archive);
        server.with(|s| {
            s.append("Archive", FakeMessage::numbered(1));
        });
        let rig = Rig::new(server);
        let now = *rig.now.lock().unwrap();
        let outcome = rig
            .engine
            .sync_outcome_at(rig.binding, SyncScope::All, now)
            .await
            .unwrap();
        assert_eq!(
            outcome,
            crate::domain::service::folder_sync::PassOutcome::Yielded
        );
        let transcript = rig.server.transcript();
        assert!(
            transcript.contains(&"SELECT Archive".to_owned()),
            "another folder still ran"
        );
        let scan = rig.state().folders["inbox"]
            .progress
            .scan
            .expect("progress stored");
        assert_eq!(scan.after, FOLDER_WINDOW_BUDGET * 1000);
        assert_eq!(scan.started.messages, count);
        let transcript = rig.pass().await;
        let first = transcript
            .iter()
            .find(|c| c.starts_with("UID FETCH"))
            .unwrap();
        assert_eq!(
            first,
            &format!("UID FETCH {}:{}", FOLDER_WINDOW_BUDGET * 1000 + 1, count)
        );
        assert_eq!(rig.live("inbox").len(), usize::try_from(count).unwrap());
        let folder = &rig.state().folders["inbox"];
        assert!(folder.progress.scan.is_none());
        assert_eq!(
            folder.messages,
            Some(count),
            "the counters the scan started from"
        );
    }

    #[tokio::test]
    async fn a_skewed_uid_distribution_never_holds_more_than_a_window() {
        let rig = Rig::new(inbox(PLAIN, 2_500));
        rig.server
            .with(|s| s.append_at("INBOX", 4_000_000_000, FakeMessage::numbered(9_999)));
        rig.pass().await;
        assert_eq!(rig.live("inbox").len(), 2_501);
        rig.server.with(|s| {
            assert!(
                s.overflows > 0,
                "the density estimate overflowed and was narrowed"
            );
            assert!(s.largest_window <= WINDOW_ROW_LIMIT);
        });
        assert!(rig.repository.largest_range_read() <= WINDOW_ROW_LIMIT);
    }

    #[tokio::test]
    async fn a_failure_after_a_committed_page_keeps_the_wake() {
        let rig = Rig::new(inbox(PLAIN, 1).folder("archive", "Archive", FolderRole::Archive));
        rig.pass().await;
        rig.repository
            .state
            .lock()
            .unwrap()
            .clear_notification_pending();
        rig.server.with(|s| {
            // The inbox shows an expunge, so it is synchronized before Archive.
            s.expunge("INBOX", 1);
            s.append("INBOX", FakeMessage::numbered(2));
            s.append("Archive", FakeMessage::numbered(3));
            s.failures.push("SELECT Archive".into());
        });
        let now = *rig.now.lock().unwrap() + Duration::minutes(1);
        assert!(
            rig.engine
                .sync_at(rig.binding, SyncScope::All, now)
                .await
                .is_err()
        );
        assert!(!rig.live("inbox").contains(&1), "the inbox page committed");
        assert!(rig.repository.state.lock().unwrap().notification_pending);
    }

    #[tokio::test]
    async fn a_reply_without_flags_under_condstore_is_refetched_without_a_counter_change() {
        let rig = Rig::new(inbox(CONDSTORE, 2));
        rig.pass().await;
        rig.server.with(|s| {
            s.set_flags("INBOX", 1, &["\\Seen"]);
            s.partial.insert(("INBOX".into(), 1));
        });
        rig.pass().await;
        let id = rig.id_at("inbox", 1).unwrap();
        assert!(
            rig.state().messages[&id].flags.is_empty(),
            "the partial reply compared nothing"
        );
        rig.server.with(|s| {
            s.partial.clear();
        });
        // Still owed after the first refetch: the repair backs off one poll interval.
        // Counters and HIGHESTMODSEQ are unchanged now: only the repair can catch it.
        rig.pass_after(6, SyncScope::All).await;
        assert_eq!(rig.state().messages[&id].flags, ["\\Seen"]);
    }

    #[tokio::test]
    async fn an_unreadable_header_is_retried_under_an_equal_highestmodseq() {
        let rig = Rig::new(inbox(CONDSTORE, 2));
        rig.server.with(|s| {
            s.oversized.insert(("INBOX".into(), 2));
        });
        rig.pass().await;
        assert_eq!(rig.live("inbox"), [1]);
        rig.server.with(|s| s.oversized.clear());
        rig.pass_after(40, SyncScope::All).await;
        assert_eq!(rig.live("inbox"), [1, 2]);
        assert_eq!(rig.state().unreadable_messages, 0);
    }

    #[tokio::test]
    async fn a_header_reply_that_omits_a_present_uid_is_retried() {
        let rig = Rig::new(inbox(PLAIN, 2));
        rig.server.with(|s| {
            s.omitted_headers.insert(("INBOX".into(), 2));
        });
        rig.pass().await;
        assert_eq!(rig.live("inbox"), [1]);
        rig.server.with(|s| s.omitted_headers.clear());
        rig.pass_after(40, SyncScope::All).await;
        assert_eq!(rig.live("inbox"), [1, 2]);
    }

    #[tokio::test]
    async fn a_window_with_a_row_without_uid_is_scanned_in_full_again() {
        let rig = Rig::new(inbox(PLAIN, 3));
        rig.pass().await;
        rig.server.with(|s| {
            s.unidentified_rows = true;
            s.expunge("INBOX", 2);
        });
        rig.pass().await;
        assert_eq!(
            rig.live("inbox"),
            [1, 2, 3],
            "no absence inferred from that window"
        );
        rig.server.with(|s| s.unidentified_rows = false);
        // Counters now match the checkpoint and the timer is not due: the owed rescan runs.
        let transcript = rig.pass().await;
        assert!(transcript.contains(&"SELECT INBOX".to_owned()));
        assert_eq!(rig.live("inbox"), [1, 3]);
    }

    #[tokio::test]
    async fn a_read_change_is_journaled_in_every_gmail_feed_that_keeps_the_message() {
        let rig = Rig::new(gmail_server());
        rig.pass().await;
        let before = rig.state().folders["inbox"].sequence;
        rig.server
            .with(|s| s.set_flags("[Gmail]/All Mail", 1, &["\\Seen"]));
        rig.pass().await;
        let inbox = &rig.state().folders["inbox"];
        assert!(inbox.sequence > before);
        assert!(
            inbox
                .journal
                .iter()
                .any(|c| c.id == "g:a1" && !c.removed && c.sequence > before)
        );
    }

    #[tokio::test]
    async fn a_new_gmail_feed_backfills_existing_members() {
        let server = gmail_server();
        let rig = Rig::new(server);
        rig.pass().await;
        rig.server
            .with(|s| s.set_labels("[Gmail]/All Mail", 1, &["\\Inbox", "Work"]));
        rig.pass().await;
        rig.server.add(CatalogFolder {
            folder: Folder {
                sync_enabled: true,
                id: "work".into(),
                parent_id: None,
                name: "Work".into(),
                role: FolderRole::Other,
                has_children: false,
                total_items: None,
            },
            path: "[Gmail]/All Mail".into(),
            detected_role: Some(FolderRole::Other),
            virtual_label: Some("Work".into()),
            physical: false,
        });
        // All Mail is unchanged: only the backfill can project the existing member.
        rig.pass().await;
        assert_eq!(
            rig.id_at("work", 1).as_ref().map(MessageId::as_str),
            Some("g:a1")
        );
        assert!(
            rig.state().folders["work"]
                .journal
                .iter()
                .any(|c| c.id == "g:a1" && !c.removed)
        );
        assert!(
            rig.state().folders["work"]
                .progress
                .backfill_after
                .is_none()
        );
    }

    #[tokio::test]
    async fn one_of_two_uids_sharing_an_id_vanishing_keeps_the_message_in_the_folder() {
        let rig = Rig::new(inbox(
            ServerCaps {
                objectid: true,
                ..PLAIN
            },
            0,
        ));
        rig.server.with(|s| {
            for n in 1..=2 {
                let mut copy = FakeMessage::numbered(n);
                copy.native.message_id = Some("o:shared".into());
                s.append("INBOX", copy);
            }
        });
        rig.pass().await;
        assert_eq!(rig.live("inbox"), [1, 2]);
        rig.server.with(|s| {
            s.expunge("INBOX", 1);
        });
        rig.pass().await;
        let journal = &rig.state().folders["inbox"].journal;
        assert!(
            !journal.iter().any(|c| c.id == "o:shared" && c.removed),
            "{journal:?}"
        );
        assert_eq!(
            rig.id_at("inbox", 2).as_ref().map(MessageId::as_str),
            Some("o:shared")
        );
    }

    async fn identical_delivery_after_move(destination_first: bool) {
        let rig = Rig::new(inbox(PLAIN, 1).folder("archive", "Archive", FolderRole::Archive));
        rig.pass().await;
        let id = rig.id_at("inbox", 1).unwrap();
        let moved = rig.server.with(|s| s.move_message("INBOX", 1, "Archive"));
        if destination_first {
            rig.pass_after(
                1,
                SyncScope::Folders {
                    ids: vec!["archive".into()],
                },
            )
            .await;
        }
        rig.pass().await;
        assert_eq!(rig.id_at("archive", moved), Some(id.clone()));
        // The same content is delivered again, independently.
        let again = rig
            .server
            .with(|s| s.append("INBOX", FakeMessage::numbered(1)));
        rig.pass().await;
        let delivered = rig.id_at("inbox", again).unwrap();
        assert_ne!(delivered, id, "an independent delivery takes its own id");
        assert_eq!(rig.id_at("archive", moved), Some(id));
    }

    #[tokio::test]
    async fn an_identical_delivery_after_a_source_first_move_gets_its_own_id() {
        identical_delivery_after_move(false).await;
    }

    #[tokio::test]
    async fn an_identical_delivery_after_a_destination_first_move_gets_its_own_id() {
        identical_delivery_after_move(true).await;
    }

    #[tokio::test]
    async fn a_large_new_mail_burst_is_fetched_in_bounded_windows_and_header_batches() {
        let rig = Rig::new(inbox(PLAIN, 1));
        rig.pass().await;
        rig.server.with(|s| {
            for n in 2..=3_001 {
                s.append("INBOX", FakeMessage::numbered(n));
            }
        });
        let transcript = rig.pass().await;
        let fetches = fetches(&transcript);
        assert!(fetches.iter().all(|c| !c.contains('*')), "{fetches:?}");
        assert!(fetches.iter().any(|c| c.starts_with("UID FETCH 2:")));
        for header in fetches.iter().filter(|c| c.ends_with("HEADERS")) {
            let uids = header
                .trim_start_matches("UID FETCH ")
                .trim_end_matches(" HEADERS");
            assert!(uids.split(',').count() <= crate::domain::sync_core::HEADER_BATCH_MAX);
        }
        assert_eq!(rig.live("inbox").len(), 3_001);
    }

    #[tokio::test]
    async fn a_status_skip_is_recorded_on_its_folder_span() {
        use std::io::Write;
        #[derive(Clone, Default)]
        struct Captured(Arc<std::sync::Mutex<Vec<u8>>>);
        impl Write for Captured {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let captured = Captured::default();
        let writer = captured.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .with_span_events(tracing_subscriber::fmt::format::FmtSpan::CLOSE)
            .finish();
        let rig = Rig::new(inbox(PLAIN, 1));
        rig.pass().await;
        {
            let _guard = tracing::subscriber::set_default(subscriber);
            rig.pass().await;
        }
        let output = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
        assert!(
            output.contains("imap.sync.folder") && output.contains("folder.decision=\"skip\"")
                || output.contains("folder.decision=skip"),
            "{output}"
        );
    }
}

/// Audit 2: progress for every plan kind, repairs, rotation and bounded retries.
mod audit2 {
    use super::*;
    use crate::domain::service::folder_sync::{PassOutcome, SyncLimits};

    const TWO_WINDOWS: SyncLimits = SyncLimits {
        folder_window_budget: 2,
        exact_attempt_budget: 256,
        backfill_batch: 500,
        backfill_batches_per_pass: 64,
        pass_work_budget: crate::domain::service::folder_sync::PASS_WORK_BUDGET,
    };

    #[tokio::test]
    async fn a_new_mail_burst_past_the_budget_resumes_from_its_cursor_and_a_later_folder_runs() {
        let server = inbox(PLAIN, 1).folder("zeta", "Zeta", FolderRole::Other);
        let rig = Rig::limited(server, TWO_WINDOWS);
        rig.pass().await;
        // Zeta was attempted more recently, so INBOX runs first in the next pass.
        rig.server.with(|s| {
            s.append("Zeta", FakeMessage::numbered(8_000));
        });
        rig.pass_after(
            1,
            SyncScope::Folders {
                ids: vec!["zeta".into()],
            },
        )
        .await;
        rig.server.with(|s| {
            for n in 2..=5_001 {
                s.append("INBOX", FakeMessage::numbered(n));
            }
            s.append("Zeta", FakeMessage::numbered(9_000));
        });
        let (outcome, transcript) = rig.outcome().await;
        assert_eq!(outcome, PassOutcome::Yielded);
        let inbox_select = transcript.iter().position(|c| c == "SELECT INBOX").unwrap();
        let zeta_select = transcript.iter().position(|c| c == "SELECT Zeta").unwrap();
        assert!(
            zeta_select > inbox_select,
            "Zeta ran after INBOX yielded: {transcript:?}"
        );
        let scan = rig.state().folders["inbox"]
            .progress
            .scan
            .expect("new-mail position stored");
        assert_eq!(scan.kind, crate::domain::sync_core::ScanKind::NewOnly);
        let covered = scan.after;
        assert!(covered > 1 && covered < 5_001);
        // The next pass continues after the cursor instead of the old UIDNEXT.
        let (_, transcript) = rig.outcome().await;
        let first = fetches(&transcript)[0].clone();
        assert!(
            first.starts_with(&format!("UID FETCH {}:", covered + 1)),
            "{first}"
        );
        rig.settle().await;
        assert_eq!(rig.live("inbox").len(), 5_001);
        assert_eq!(rig.state().folders["inbox"].uid_next, UidNext::new(5_002));
        assert!(rig.state().folders["inbox"].progress.scan.is_none());
    }

    #[tokio::test]
    async fn a_changedsince_sweep_past_the_budget_continues_in_bounded_windows() {
        let server = inbox(CONDSTORE, 3_000).folder("zeta", "Zeta", FolderRole::Other);
        let rig = Rig::limited(server, TWO_WINDOWS);
        rig.settle().await;
        rig.server.with(|s| {
            s.append("Zeta", FakeMessage::numbered(8_000));
        });
        rig.pass_after(
            1,
            SyncScope::Folders {
                ids: vec!["zeta".into()],
            },
        )
        .await;
        rig.server.with(|s| {
            for uid in 1..=3_000 {
                s.set_flags("INBOX", uid, &["\\Seen"]);
            }
            s.append("Zeta", FakeMessage::numbered(9_000));
        });
        let (outcome, transcript) = rig.outcome().await;
        assert_eq!(outcome, PassOutcome::Yielded);
        assert!(transcript.contains(&"ABANDON".to_owned()), "{transcript:?}");
        let zeta = transcript.iter().position(|c| c == "SELECT Zeta").unwrap();
        let abandon = transcript.iter().position(|c| c == "ABANDON").unwrap();
        assert!(zeta > abandon, "a later folder still ran");
        let scan = rig.state().folders["inbox"].progress.scan.unwrap();
        assert!(matches!(
            scan.kind,
            crate::domain::sync_core::ScanKind::ChangedSince { .. }
        ));
        let (_, transcript) = rig.outcome().await;
        let windows = fetches(&transcript)
            .into_iter()
            .filter(|c| c.contains("CHANGEDSINCE"))
            .collect::<Vec<_>>();
        assert_eq!(
            windows,
            [
                "UID FETCH 1:1000 CHANGEDSINCE 3000",
                "UID FETCH 1001:2000 CHANGEDSINCE 3000"
            ],
            "bounded windows from the stored position, not the whole folder again"
        );
        rig.settle().await;
        let state = rig.state();
        assert!(
            state
                .messages
                .values()
                .filter(|m| m.folder_id == FolderId::from("inbox"))
                .all(|m| m.flags == ["\\Seen"])
        );
        assert!(state.folders["inbox"].progress.scan.is_none());
    }

    #[tokio::test]
    async fn continuous_arrivals_cannot_postpone_the_flag_sweep_without_condstore() {
        let rig = Rig::new(inbox(PLAIN, 2));
        rig.pass().await;
        rig.server.with(|s| s.set_flags("INBOX", 1, &["\\Flagged"]));
        for n in 3..=40 {
            rig.server.with(|s| {
                s.append("INBOX", FakeMessage::numbered(n));
            });
            rig.pass().await;
        }
        let id = rig.id_at("inbox", 1).unwrap();
        assert_eq!(rig.state().messages[&id].flags, ["\\Flagged"]);
    }

    #[tokio::test]
    async fn a_paid_rescan_is_not_repeated_and_a_cut_rescan_resumes() {
        let rig = Rig::limited(inbox(PLAIN, 2_500), TWO_WINDOWS);
        rig.settle().await;
        rig.server.with(|s| s.unidentified_rows = true);
        rig.server
            .with(|s| s.append("INBOX", FakeMessage::numbered(2_501)));
        rig.outcome().await;
        assert!(rig.state().folders["inbox"].progress.rescan_required);
        rig.server.with(|s| s.unidentified_rows = false);
        // The rescan needs more than two windows: it is cut, and resumes, not restarts.
        let (outcome, _) = rig.outcome().await;
        assert_eq!(outcome, PassOutcome::Yielded);
        let folder = rig.state().folders["inbox"].clone();
        assert!(
            !folder.progress.rescan_required,
            "consumed when the rescan started"
        );
        assert!(folder.progress.scan.is_some_and(|scan| scan.after > 0));
        rig.settle().await;
        // Equal counters and a recent scan: STATUS only.
        let (_, transcript) = rig.outcome().await;
        assert_eq!(transcript, ["LIST", "STATUS INBOX", "LOGOUT"]);
    }

    #[tokio::test]
    async fn an_inline_unreadable_arrival_is_retried_before_the_full_scan_timer() {
        let rig = Rig::new(inbox(PLAIN, 1));
        rig.pass().await;
        rig.server.with(|s| {
            let uid = s.append("INBOX", FakeMessage::numbered(2));
            s.oversized.insert(("INBOX".into(), uid));
        });
        rig.pass().await;
        assert_eq!(rig.live("inbox"), [1]);
        assert_eq!(rig.state().unreadable_messages, 1);
        rig.server.with(|s| s.oversized.clear());
        // Counters unchanged and the timer not due: only the unreadable retry selects.
        let transcript = rig.pass_after(11, SyncScope::All).await;
        assert!(
            transcript.contains(&"SELECT INBOX".to_owned()),
            "{transcript:?}"
        );
        assert_eq!(rig.live("inbox"), [1, 2]);
        assert_eq!(rig.state().unreadable_messages, 0);
    }

    #[tokio::test]
    async fn a_blocked_low_repair_page_does_not_hide_a_recoverable_higher_uid() {
        let rig = Rig::new(inbox(CONDSTORE, 0));
        rig.pass().await;
        let limit = u32::try_from(crate::domain::sync_core::HEADER_BATCH_MAX).unwrap();
        rig.server.with(|s| {
            for n in 1..=limit + 1 {
                s.append("INBOX", FakeMessage::numbered(n));
            }
            // The first page stays omitted although present; the last UID is too.
            for uid in 1..=limit + 1 {
                s.omitted_headers.insert(("INBOX".into(), uid));
            }
        });
        rig.pass().await;
        rig.server.with(|s| {
            s.omitted_headers.remove(&("INBOX".into(), limit + 1));
        });
        rig.pass_after(6, SyncScope::All).await;
        assert!(
            rig.id_at("inbox", limit + 1).is_some(),
            "the higher UID was reached"
        );
    }

    #[tokio::test]
    async fn an_omitted_uid_that_was_expunged_stops_being_pending() {
        let rig = Rig::new(inbox(CONDSTORE, 1));
        rig.pass().await;
        rig.server.with(|s| {
            let uid = s.append("INBOX", FakeMessage::numbered(2));
            s.omitted_headers.insert(("INBOX".into(), uid));
        });
        rig.pass().await;
        assert!(
            rig.repository
                .unreadable
                .lock()
                .unwrap()
                .contains_key(&("inbox".into(), 1, 2))
        );
        // Counters are unchanged, so only the repair selects; the UID is expunged just
        // before its header refetch, which leaves it out again.
        rig.server.before("UID FETCH 2 HEADERS", |s| {
            s.expunge("INBOX", 2);
        });
        let transcript = rig.pass_after(6, SyncScope::All).await;
        assert!(
            transcript.contains(&"UID FETCH 2".to_owned()),
            "presence check: {transcript:?}"
        );
        assert!(rig.repository.unreadable.lock().unwrap().is_empty());
        assert!(rig.state().folders["inbox"].progress.repair_due.is_none());
    }

    #[tokio::test]
    async fn a_pass_yields_before_the_session_transfer_allowance_runs_out() {
        let rig = Rig::new(inbox(PLAIN, 3_000));
        rig.server
            .with(|s| s.transfer_left = 16 * 1024 * 1024 + 100_000);
        let (outcome, _) = rig.outcome().await;
        assert_eq!(outcome, PassOutcome::Yielded);
        assert!(rig.state().folders["inbox"].progress.scan.is_some());
    }

    #[tokio::test]
    async fn an_overflowing_window_charges_every_attempt_to_the_budget() {
        // A dense block under one far UID: the density estimate overflows the window.
        let budget = 2;
        let rig = Rig::limited(
            inbox(PLAIN, 2_499),
            SyncLimits {
                folder_window_budget: budget,
                ..TWO_WINDOWS
            },
        );
        rig.server.with(|s| {
            s.append_at("INBOX", 1_000_000, FakeMessage::numbered(1_000_000));
        });
        let (outcome, transcript) = rig.outcome().await;
        assert_eq!(outcome, PassOutcome::Yielded);
        assert!(rig.server.with(|s| s.overflows) > 0);
        let attempts = fetches(&transcript)
            .iter()
            .filter(|c| !c.ends_with("HEADERS"))
            .count();
        assert_eq!(attempts, usize::try_from(budget).unwrap(), "{transcript:?}");
        rig.settle().await;
        assert_eq!(rig.live("inbox").len(), 2_500);
    }

    #[tokio::test]
    async fn a_folder_starved_by_a_failing_deletion_folder_goes_first() {
        let rig = Rig::new(inbox(PLAIN, 2).folder("zeta", "Zeta", FolderRole::Other));
        rig.pass().await;
        rig.server.with(|s| {
            s.append("Zeta", FakeMessage::numbered(10));
        });
        for _ in 0..12 {
            rig.server.with(|s| {
                // INBOX keeps showing a deletion and keeps failing at SELECT.
                let uid = s.append("INBOX", FakeMessage::numbered(20));
                s.expunge("INBOX", uid);
                s.failures.push("SELECT INBOX".into());
            });
            let now = *rig.now.lock().unwrap() + Duration::minutes(1);
            *rig.now.lock().unwrap() = now;
            let _ = rig.engine.sync_at(rig.binding, SyncScope::All, now).await;
        }
        assert!(rig.id_at("zeta", 1).is_some(), "Zeta was synchronized");
    }
}

/// Audit 3: bounded resumed sweeps, durable repair cursors, STATUS rotation,
/// presence classification, feed membership and exact attempts.
mod audit3 {
    use super::*;
    use crate::domain::service::folder_sync::{PassOutcome, SyncLimits};
    use crate::domain::sync_core::{ScanKind, WINDOW_ROW_LIMIT};

    const TWO_WINDOWS: SyncLimits = SyncLimits {
        folder_window_budget: 2,
        exact_attempt_budget: 256,
        backfill_batch: 500,
        backfill_batches_per_pass: 64,
        pass_work_budget: crate::domain::service::folder_sync::PASS_WORK_BUDGET,
    };

    #[tokio::test]
    async fn a_failed_changedsince_stream_stores_its_restart_before_the_error() {
        let rig = Rig::new(inbox(CONDSTORE, 1_200));
        rig.pass().await;
        rig.server.with(|s| {
            for uid in 1..=1_200 {
                s.set_flags("INBOX", uid, &["\\Seen"]);
            }
            s.fail_stream_read = true;
        });
        let now = *rig.now.lock().unwrap() + Duration::minutes(1);
        *rig.now.lock().unwrap() = now;
        assert!(
            rig.engine
                .sync_at(rig.binding, SyncScope::All, now)
                .await
                .is_err()
        );
        let scan = rig.state().folders["inbox"]
            .progress
            .scan
            .expect("restart stored");
        assert!(matches!(scan.kind, ScanKind::ChangedSince { .. }));
        // The next round continues in bounded windows, never the whole stream again.
        let transcript = rig.pass().await;
        assert!(
            fetches(&transcript)
                .iter()
                .filter(|c| c.contains("CHANGEDSINCE"))
                .all(|c| !c.starts_with("UID FETCH 1:1200")),
            "{transcript:?}"
        );
        let state = rig.state();
        assert!(state.messages.values().all(|m| m.flags == ["\\Seen"]));
    }

    #[tokio::test]
    async fn a_resumed_changedsince_window_past_the_row_limit_is_narrowed_and_charged() {
        let rig = Rig::new(inbox(CONDSTORE, 2_500));
        rig.pass().await;
        rig.server.with(|s| {
            for uid in 1..=2_500 {
                s.set_flags("INBOX", uid, &["\\Seen"]);
            }
            s.fail_stream_read = true;
        });
        let now = *rig.now.lock().unwrap() + Duration::minutes(1);
        *rig.now.lock().unwrap() = now;
        assert!(
            rig.engine
                .sync_at(rig.binding, SyncScope::All, now)
                .await
                .is_err()
        );
        // The server now repeats every row three times: a 1,000-UID window answers
        // with 3,000 rows, more than a window may hold.
        rig.server.with(|s| {
            s.repeat_rows = 3;
            s.overflows = 0;
            s.largest_window = 0;
        });
        rig.settle().await;
        rig.server.with(|s| {
            assert!(s.overflows > 0, "the resumed sweep used bounded windows");
            assert!(s.largest_window <= WINDOW_ROW_LIMIT);
        });
        let state = rig.state();
        assert!(state.messages.values().all(|m| m.flags == ["\\Seen"]));
        assert!(state.folders["inbox"].progress.scan.is_none());
    }

    #[tokio::test]
    async fn a_repair_cursor_survives_a_round_boundary() {
        let rig = Rig::limited(inbox(CONDSTORE, 0), TWO_WINDOWS);
        rig.pass().await;
        let limit = u32::try_from(crate::domain::sync_core::HEADER_BATCH_MAX).unwrap();
        rig.server.with(|s| {
            for n in 1..=2 * limit + 1 {
                s.append("INBOX", FakeMessage::numbered(n));
                // Present but always left out of header replies, except the last later.
                s.omitted_headers.insert(("INBOX".into(), n));
            }
        });
        rig.settle().await;
        rig.server.with(|s| {
            s.omitted_headers.remove(&("INBOX".into(), 2 * limit + 1));
        });
        // Two repair pages fill a round; the third (the recoverable UID) is reached
        // only if the cursor survives the boundary.
        for _ in 0..3 {
            rig.pass_after(6, SyncScope::All).await;
        }
        assert!(rig.id_at("inbox", 2 * limit + 1).is_some());
    }

    #[tokio::test]
    async fn a_peer_that_closes_before_answering_logout_keeps_the_completed_pass() {
        let rig = Rig::new(inbox(PLAIN, 1));
        rig.server.with(|s| s.failures.push("LOGOUT".into()));
        let now = *rig.now.lock().unwrap();
        assert!(
            rig.engine
                .sync_at(rig.binding, SyncScope::All, now)
                .await
                .is_ok()
        );
        assert!(rig.id_at("inbox", 1).is_some());
    }

    #[tokio::test]
    async fn a_folder_whose_status_keeps_failing_rotates_behind_a_dirty_one() {
        let rig = Rig::new(inbox(PLAIN, 1).folder("zeta", "Zeta", FolderRole::Other));
        rig.pass().await;
        rig.server.with(|s| {
            s.append("Zeta", FakeMessage::numbered(5));
        });
        for _ in 0..3 {
            rig.server.with(|s| s.failures.push("STATUS INBOX".into()));
            let now = *rig.now.lock().unwrap() + Duration::minutes(1);
            *rig.now.lock().unwrap() = now;
            let _ = rig.engine.sync_at(rig.binding, SyncScope::All, now).await;
        }
        assert!(rig.id_at("zeta", 1).is_some(), "Zeta was synchronized");
    }

    #[tokio::test]
    async fn an_ambiguous_presence_reply_keeps_the_uid_and_owes_a_full_scan() {
        let rig = Rig::new(inbox(CONDSTORE, 1));
        rig.pass().await;
        rig.server.with(|s| {
            s.append("INBOX", FakeMessage::numbered(2));
        });
        // UID 2 goes before its header FETCH, whose reply and the presence reply both
        // carry a row without a UID: its absence is not proven.
        rig.server.before("UID FETCH 2 HEADERS", |s| {
            s.expunge("INBOX", 2);
            s.unidentified_rows = true;
        });
        rig.pass().await;
        rig.server.with(|s| s.unidentified_rows = false);
        assert!(
            rig.repository
                .unreadable
                .lock()
                .unwrap()
                .contains_key(&("inbox".into(), 1, 2))
        );
        assert!(rig.state().folders["inbox"].progress.rescan_required);
    }

    #[tokio::test]
    async fn a_known_uid_missing_from_a_flag_refresh_departs_with_its_journal_entry() {
        let rig = Rig::new(inbox(CONDSTORE, 2));
        rig.pass().await;
        rig.server.with(|s| {
            s.set_flags("INBOX", 2, &["\\Seen"]);
            s.partial.insert(("INBOX".into(), 2));
        });
        rig.pass().await;
        let id = rig.id_at("inbox", 2).unwrap();
        // Gone before the refresh: the exact reply accounts for every row.
        rig.server.before("UID FETCH 2", |s| {
            s.expunge("INBOX", 2);
        });
        rig.pass_after(6, SyncScope::All).await;
        assert_eq!(rig.live("inbox"), [1]);
        let journal = &rig.state().folders["inbox"].journal;
        assert!(
            journal.iter().any(|c| c.id == id && c.removed),
            "{journal:?}"
        );
    }

    #[tokio::test]
    async fn a_persistently_partial_reply_backs_off_instead_of_selecting_every_pass() {
        let rig = Rig::new(inbox(CONDSTORE, 1));
        rig.pass().await;
        rig.server.with(|s| {
            s.set_flags("INBOX", 1, &["\\Seen"]);
            s.partial.insert(("INBOX".into(), 1));
        });
        rig.pass().await;
        let transcript = rig.pass().await;
        assert_eq!(transcript, ["LIST", "STATUS INBOX", "LOGOUT"]);
    }

    #[tokio::test]
    async fn a_surviving_same_id_feed_uid_keeps_the_feed_membership() {
        let rig = Rig::new(gmail_server());
        rig.server.with(|s| {
            let mut twin = FakeMessage::numbered(1);
            twin.labels = Some(vec!["\\Inbox".into()]);
            twin.native.message_id = Some("g:a1".into());
            s.append("[Gmail]/All Mail", twin);
        });
        rig.pass().await;
        let before = rig.state().folders["inbox"].sequence;
        rig.server.with(|s| {
            s.expunge("[Gmail]/All Mail", 1);
        });
        rig.pass().await;
        let inbox = &rig.state().folders["inbox"];
        assert!(
            !inbox
                .journal
                .iter()
                .any(|c| c.id == "g:a1" && c.removed && c.sequence > before),
            "{:?}",
            inbox.journal
        );
        assert_eq!(
            rig.id_at("inbox", 2).as_ref().map(MessageId::as_str),
            Some("g:a1")
        );
    }

    #[tokio::test]
    async fn a_gmail_row_without_labels_is_refetched_not_projected_as_empty() {
        let rig = Rig::new(gmail_server());
        rig.pass().await;
        let before = rig.state().folders["inbox"].sequence;
        rig.server.with(|s| {
            let folder = s.folders.get_mut("[Gmail]/All Mail").unwrap();
            let message = folder.messages.get_mut(&1).unwrap();
            message.labels = None;
            message.flags = vec!["\\Seen".into()];
            message.modseq += 100;
            folder.highest_modseq += 100;
        });
        rig.pass().await;
        assert_eq!(
            rig.id_at("inbox", 1).as_ref().map(MessageId::as_str),
            Some("g:a1")
        );
        let inbox = &rig.state().folders["inbox"];
        assert!(
            !inbox
                .journal
                .iter()
                .any(|c| c.removed && c.sequence > before)
        );
        assert!(
            rig.repository
                .stale
                .lock()
                .unwrap()
                .contains(&("all".into(), 1, 1))
        );
    }

    #[tokio::test]
    async fn headers_wait_for_transfer_room_for_their_worst_case_response() {
        let rig = Rig::new(inbox(PLAIN, 3).folder("zeta", "Zeta", FolderRole::Other));
        rig.server.with(|s| {
            s.append("Zeta", FakeMessage::numbered(9));
            // Room for a metadata window (16 MiB reserve) but not for a 26 MiB header reply.
            s.transfer_left = 30 * 1024 * 1024;
        });
        let (outcome, transcript) = rig.outcome().await;
        assert_eq!(outcome, PassOutcome::Yielded);
        assert!(
            !transcript.iter().any(|c| c.ends_with("HEADERS")),
            "{transcript:?}"
        );
        assert!(
            transcript.contains(&"SELECT Zeta".to_owned()),
            "later folders still run"
        );
        rig.server.with(|s| s.transfer_left = usize::MAX);
        rig.settle().await;
        assert_eq!(rig.live("inbox"), [1, 2, 3]);
    }

    #[tokio::test]
    async fn exact_attempts_are_charged_and_resume_next_round() {
        let rig = Rig::limited(
            inbox(PLAIN, 3),
            SyncLimits {
                folder_window_budget: 64,
                exact_attempt_budget: 3,
                ..TWO_WINDOWS
            },
        );
        rig.server.with(|s| {
            s.omitted_headers.insert(("INBOX".into(), 2));
        });
        // Three attempts: the header batch, the presence check of the UID it left
        // out, and none for the repair's header retry, which needs one in reserve.
        let (outcome, transcript) = rig.outcome().await;
        assert_eq!(outcome, PassOutcome::Yielded);
        assert_eq!(
            transcript,
            [
                "LIST",
                "STATUS INBOX",
                "SELECT INBOX",
                "UID FETCH 1:3",
                "UID FETCH 1,2,3 HEADERS",
                "UID FETCH 2",
                "LOGOUT",
            ]
        );
        rig.server.with(|s| s.omitted_headers.clear());
        rig.settle().await;
        assert_eq!(rig.live("inbox"), [1, 2, 3]);
    }
}

/// Audit 4: deadlines, STATUS rotation and exact accounting in the driver.
mod audit4 {
    use super::*;
    use crate::domain::service::folder_sync::{PassOutcome, SyncLimits};

    #[tokio::test(start_paused = true)]
    async fn a_slow_status_prefix_rotates_until_a_dirty_folder_is_synchronized() {
        let server = FakeServer::new(PLAIN)
            .folder("a", "A", FolderRole::Other)
            .folder("b", "B", FolderRole::Other)
            .folder("c", "C", FolderRole::Other)
            .folder("d", "D", FolderRole::Other);
        let rig = Rig::limited(
            server,
            SyncLimits {
                pass_work_budget: std::time::Duration::from_secs(10),
                ..SyncLimits::default()
            },
        );
        rig.pass().await;
        // Three folders whose STATUS succeeds slowly fill a pass on their own; the
        // folder with new mail comes after them.
        rig.server.with(|s| {
            for path in ["A", "B", "C"] {
                s.slow_status
                    .insert(path.into(), std::time::Duration::from_secs(4));
            }
            s.append("D", FakeMessage::numbered(1));
        });
        for _ in 0..4 {
            rig.pass().await;
        }
        assert_eq!(rig.live("d"), [1]);
    }

    #[test]
    fn a_folder_document_without_its_indexed_mailbox_fails_to_load() {
        let folder = FolderState::new(
            Folder {
                sync_enabled: true,
                id: "inbox".into(),
                parent_id: None,
                name: "INBOX".into(),
                role: FolderRole::Inbox,
                has_children: false,
                total_items: None,
            },
            "INBOX".into(),
        );
        let stored = serde_json::to_value(&folder).unwrap();
        assert_eq!(
            stored["projection"]["indexed_source"],
            serde_json::Value::Null
        );
        assert!(serde_json::from_value::<FolderState>(stored.clone()).is_ok());
        let mut without_field = stored.clone();
        without_field["projection"]
            .as_object_mut()
            .unwrap()
            .remove("indexed_source");
        assert!(serde_json::from_value::<FolderState>(without_field).is_err());
        let mut without_projection = stored;
        without_projection
            .as_object_mut()
            .unwrap()
            .remove("projection");
        assert!(serde_json::from_value::<FolderState>(without_projection).is_err());
    }

    #[tokio::test]
    async fn every_split_exact_attempt_is_granted_and_charged() {
        let rig = Rig::limited(
            inbox(PLAIN, 3),
            SyncLimits {
                exact_attempt_budget: 3,
                ..SyncLimits::default()
            },
        );
        // The reader sends one UID per attempt: three header attempts for three
        // UIDs. Each is charged before its command, and a header attempt keeps one
        // in reserve, so the third waits.
        rig.server.with(|s| s.uid_attempt_size = Some(1));
        let (outcome, transcript) = rig.outcome().await;
        assert_eq!(outcome, PassOutcome::Yielded);
        assert_eq!(
            transcript,
            [
                "LIST",
                "STATUS INBOX",
                "SELECT INBOX",
                "UID FETCH 1:3",
                "UID FETCH 1 HEADERS",
                "UID FETCH 2 HEADERS",
                "ABANDON",
                "LOGOUT",
            ]
        );
    }

    #[tokio::test]
    async fn an_inline_window_without_room_for_a_header_reply_fetches_metadata() {
        let rig = Rig::new(inbox(PLAIN, 1));
        rig.pass().await;
        rig.server.with(|s| {
            s.append("INBOX", FakeMessage::numbered(2));
            // Room for a metadata reply and the reserve, not for a 26 MiB header reply.
            s.transfer_left = 33 * 1024 * 1024;
        });
        let transcript = rig.pass().await;
        assert!(
            transcript.iter().any(|c| c == "UID FETCH 2:2"),
            "{transcript:?}"
        );
        assert!(
            !transcript.iter().any(|c| c.ends_with("HEADERS")),
            "{transcript:?}"
        );
    }

    #[tokio::test]
    async fn the_last_paid_flag_refresh_is_classified_before_the_budget_stops_it() {
        let rig = Rig::new(inbox(CONDSTORE, 2));
        rig.pass().await;
        rig.server.with(|s| {
            s.set_flags("INBOX", 2, &["\\Seen"]);
            s.partial.insert(("INBOX".into(), 2));
        });
        rig.pass().await;
        let id = rig.id_at("inbox", 2).unwrap();
        // Exactly one exact attempt: the refresh itself. Its reply omits UID 2,
        // which is gone, and that conclusive reply is acted on.
        let rig = rig.relimit(SyncLimits {
            exact_attempt_budget: 1,
            ..SyncLimits::default()
        });
        rig.server.before("UID FETCH 2", |s| {
            s.expunge("INBOX", 2);
        });
        rig.pass_after(6, SyncScope::All).await;
        assert_eq!(rig.live("inbox"), [1]);
        let journal = &rig.state().folders["inbox"].journal;
        assert!(
            journal.iter().any(|c| c.id == id && c.removed),
            "{journal:?}"
        );
    }

    #[tokio::test]
    async fn removing_a_label_from_one_of_two_uids_keeps_the_feed_membership() {
        let rig = Rig::new(gmail_server());
        rig.server.with(|s| {
            let mut twin = FakeMessage::numbered(1);
            twin.labels = Some(vec!["\\Inbox".into()]);
            twin.native.message_id = Some("g:a1".into());
            s.append("[Gmail]/All Mail", twin);
        });
        rig.pass().await;
        let before = rig.state().folders["inbox"].sequence;
        rig.server.with(|s| {
            s.set_labels("[Gmail]/All Mail", 1, &[]);
        });
        rig.pass().await;
        assert_eq!(rig.id_at("inbox", 1), None);
        assert_eq!(
            rig.id_at("inbox", 2).as_ref().map(MessageId::as_str),
            Some("g:a1")
        );
        let inbox = &rig.state().folders["inbox"];
        assert!(
            !inbox
                .journal
                .iter()
                .any(|c| c.id == "g:a1" && c.removed && c.sequence > before),
            "{:?}",
            inbox.journal
        );
    }

    #[tokio::test]
    async fn a_new_gmail_row_without_labels_owes_a_refetch() {
        let rig = Rig::new(gmail_server());
        rig.pass().await;
        rig.server.with(|s| {
            let mut message = FakeMessage::numbered(2);
            message.native.message_id = Some("g:a2".into());
            s.append("[Gmail]/All Mail", message);
        });
        rig.pass().await;
        assert_eq!(
            rig.id_at("all", 2).as_ref().map(MessageId::as_str),
            Some("g:a2")
        );
        assert!(
            rig.repository
                .stale
                .lock()
                .unwrap()
                .contains(&("all".into(), 1, 2))
        );
        // The refetch reads the labels and projects the row.
        rig.server.with(|s| {
            s.set_labels("[Gmail]/All Mail", 2, &["\\Inbox"]);
        });
        rig.pass_after(6, SyncScope::All).await;
        assert_eq!(
            rig.id_at("inbox", 2).as_ref().map(MessageId::as_str),
            Some("g:a2")
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_folder_the_status_slice_cuts_off_goes_first_with_its_full_limit() {
        let server = FakeServer::new(PLAIN)
            .folder("a", "A", FolderRole::Other)
            .folder("b", "B", FolderRole::Other)
            .folder("c", "C", FolderRole::Other)
            .folder("d", "D", FolderRole::Other);
        let rig = Rig::limited(
            server,
            SyncLimits {
                pass_work_budget: std::time::Duration::from_secs(20),
                ..SyncLimits::default()
            },
        );
        rig.pass().await;
        // A 10-second STATUS slice: three 3-second STATUS calls leave the dirty last
        // folder one second, and its normal 12-second STATUS is longer than any slice
        // but within the 30-second command limit.
        rig.server.with(|s| {
            for path in ["A", "B", "C"] {
                s.slow_status
                    .insert(path.into(), std::time::Duration::from_secs(3));
            }
            s.slow_status
                .insert("D".into(), std::time::Duration::from_secs(12));
            s.append("D", FakeMessage::numbered(1));
        });
        for _ in 0..4 {
            rig.pass().await;
        }
        assert_eq!(rig.live("d"), [1]);
    }

    #[tokio::test]
    async fn an_expunge_and_a_label_edit_in_one_page_end_a_feed_membership() {
        let rig = Rig::new(gmail_server());
        rig.server.with(|s| {
            let mut twin = FakeMessage::numbered(1);
            twin.labels = Some(vec!["\\Inbox".into()]);
            twin.native.message_id = Some("g:a1".into());
            s.append("[Gmail]/All Mail", twin);
        });
        rig.pass().await;
        let before = rig.state().folders["inbox"].sequence;
        // One page: UID 1 is expunged and UID 2, the same message, loses \Inbox.
        rig.server.with(|s| {
            s.expunge("[Gmail]/All Mail", 1);
            s.set_labels("[Gmail]/All Mail", 2, &[]);
        });
        rig.pass().await;
        assert_eq!(rig.id_at("inbox", 1), None);
        assert_eq!(rig.id_at("inbox", 2), None);
        let inbox = &rig.state().folders["inbox"];
        assert!(
            inbox
                .journal
                .iter()
                .any(|c| c.id == "g:a1" && c.removed && c.sequence > before),
            "{:?}",
            inbox.journal
        );
    }
}

mod address_space;
