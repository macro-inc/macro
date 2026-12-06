mod authentication;
use super::*;
use crate::domain::inbound::ImapDrafts;
use crate::outbound::network::LocalEndpoints;
use std::collections::BTreeMap;

pub(crate) mod fence;
mod idle_gap;
mod submission;

pub(super) fn committed_inbox() -> FolderState {
    FolderState {
        monitored: true,
        virtual_label: None,
        uid_next: Some(UidNext::new(2).unwrap()),
        phantom: None,
        detected_role: Some(FolderRole::Inbox),
        folder: Folder {
            sync_enabled: true,
            id: "inbox".into(),
            parent_id: None,
            name: "Inbox".into(),
            role: FolderRole::Inbox,
            has_children: false,
            total_items: Some(1),
        },
        path: "INBOX".into(),
        uid_validity: UidValidity::new(1),
        highest_modseq: Some(ModSeq::new(1).unwrap()),
        messages: None,
        last_full_sync: None,
        full_sync_due: None,
        physical: true,
        progress: Default::default(),
        projection: Default::default(),
        sequence: 1,
        journal: Vec::new(),
    }
}

/// What a lab account holds, read through the synchronization reader: every
/// physical folder's rows and headers, and each Gmail label feed's members.
pub(super) struct LabFolder {
    pub(super) folder: Folder,
    pub(super) path: String,
    pub(super) uid_validity: u32,
    pub(super) highest_modseq: Option<u64>,
    pub(super) virtual_label: Option<String>,
    pub(super) messages: Vec<LabMessage>,
}
pub(super) struct LabMessage {
    pub(super) uid: u32,
    pub(super) flags: Vec<String>,
    pub(super) labels: Option<Vec<String>>,
    pub(super) modseq: Option<u64>,
    pub(super) native: crate::domain::sync_core::NativeIds,
    pub(super) size: u32,
    pub(super) mime: Vec<u8>,
}

pub(super) async fn lab_snapshot(
    protocol: &ProtocolTransport,
    credentials: &Credentials,
) -> Result<Vec<LabFolder>, Error> {
    use crate::domain::sync_core::UidRange;
    let mut reader = protocol.open_folders(credentials).await?;
    let catalog = reader
        .catalog(&crate::domain::account_settings::FolderPreferences::default())
        .await?;
    let mut folders = Vec::new();
    for entry in catalog.iter().filter(|entry| entry.physical) {
        let Some(selected) = reader.select(&entry.path).await? else {
            continue;
        };
        let mut uids = Vec::new();
        if let Some(last) = selected
            .uid_next
            .map(|next| next.get() - 1)
            .filter(|last| *last > 0)
        {
            reader
                .fetch(
                    FetchSet::Window(UidRange {
                        first: Uid::MIN,
                        last: Uid::new(last).unwrap(),
                    }),
                    FetchItems { headers: false },
                    None,
                )
                .await?;
            while let Some(rows) = reader.next_rows(1000).await? {
                uids.extend(rows.page.rows.into_iter().map(|row| row.uid));
            }
        }
        let mut messages = Vec::new();
        for chunk in uids.chunks(1000) {
            reader
                .fetch(
                    FetchSet::Uids(chunk.to_vec()),
                    FetchItems { headers: true },
                    None,
                )
                .await?;
            while let Some(mut rows) = reader.next_rows(1000).await? {
                for row in rows.page.rows {
                    messages.push(LabMessage {
                        uid: row.uid.get(),
                        flags: row.flags.unwrap_or_default(),
                        labels: row.labels,
                        modseq: row.modseq.map(ModSeq::get),
                        native: row.native,
                        size: row.size.unwrap_or(0),
                        mime: rows.headers.remove(&row.uid).unwrap_or_default(),
                    });
                }
            }
        }
        folders.push(LabFolder {
            folder: entry.folder.clone(),
            path: entry.path.clone(),
            uid_validity: selected.uid_validity.map_or(0, UidValidity::get),
            highest_modseq: selected.highest_modseq.map(ModSeq::get),
            virtual_label: entry.virtual_label.clone(),
            messages,
        });
    }
    for entry in catalog
        .iter()
        .filter(|entry| !entry.physical && entry.folder.sync_enabled)
    {
        let Some(label) = &entry.virtual_label else {
            continue;
        };
        let Some(all) = folders.iter().find(|f| f.path == entry.path) else {
            continue;
        };
        let messages = all
            .messages
            .iter()
            .filter(|m| {
                m.labels
                    .as_ref()
                    .is_some_and(|labels| labels.contains(label))
            })
            .map(|m| LabMessage {
                uid: m.uid,
                flags: m.flags.clone(),
                labels: m.labels.clone(),
                modseq: m.modseq,
                native: m.native.clone(),
                size: m.size,
                mime: m.mime.clone(),
            })
            .collect();
        folders.push(LabFolder {
            folder: entry.folder.clone(),
            path: entry.path.clone(),
            uid_validity: all.uid_validity,
            highest_modseq: all.highest_modseq,
            virtual_label: entry.virtual_label.clone(),
            messages,
        });
    }
    reader.logout().await?;
    Ok(folders)
}

#[test]
fn a_uid_fetch_answer_ignores_an_unsolicited_fetch_for_another_message() {
    // (UID, FLAGS) in arrival order: the server reports another message's flag
    // change before answering the requested UID.
    let responses = [
        (Some(41), "\\Seen"),
        (None, "\\Flagged"),
        (Some(42), "\\Answered"),
    ];
    let answer = super::response_for(&responses, 42, |(uid, _)| *uid);
    assert_eq!(answer.map(|(_, flags)| *flags), Some("\\Answered"));
    assert!(super::response_for(&responses, 43, |(uid, _)| *uid).is_none());
}

#[test]
fn an_unguarded_keyword_write_changes_only_keywords() {
    let current = ["\\Seen".to_owned(), "kept".to_owned(), "old".to_owned()];
    let (added, removed) = super::keyword_changes(&current, vec!["kept".into(), "new".into()]);
    assert_eq!(added, ["new"]);
    assert_eq!(removed, ["old"]);
}

#[test]
fn editing_a_tag_never_adds_or_removes_the_servers_dollar_keywords() {
    let current = [
        "\\Seen".to_owned(),
        "$HasAttachment".to_owned(),
        "$X-ME-Annot-2".to_owned(),
        "hello".to_owned(),
    ];
    let (added, removed) =
        super::keyword_changes(&current, vec!["hello2".into(), "$IsTrusted".into()]);
    assert_eq!(added, ["hello2"]);
    assert_eq!(removed, ["hello"]);
}

#[test]
fn a_guarded_tag_replacement_keeps_system_flags_and_dollar_keywords() {
    let current = [
        "\\Seen",
        "\\Recent",
        "$HasAttachment",
        "$X-ME-Annot-2",
        "hello",
    ]
    .map(String::from)
    .to_vec();
    assert_eq!(
        super::keyword_replacement(current, vec!["hello2".into(), "$Junk".into()]),
        ["\\Seen", "$HasAttachment", "$X-ME-Annot-2", "hello2"]
    );
}

#[test]
fn bcc_headers_and_continuations_are_not_transmitted() {
    let source=b"From: sender@example.net\r\nTo: visible@example.net\r\nBcc: hidden@example.net,\r\n another@example.net\r\nResent-Bcc: secret@example.net\r\nSubject: privacy\r\n\r\nBody containing Bcc: stays.";
    let wire = without_bcc(source).unwrap();
    assert!(!wire.contains("hidden@example.net"));
    assert!(!wire.contains("another@example.net"));
    assert!(!wire.contains("secret@example.net"));
    assert!(wire.contains("Body containing Bcc: stays."));
}

#[tokio::test]
#[ignore = "requires docker/imap-lab running with generated trust root"]
async fn real_tls_accounts_are_isolated_and_flags_move_and_smtp_work() {
    let ca = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docker/imap-lab/generated/ca.pem"),
    )
    .unwrap();
    let connector = Connector::new(LocalEndpoints {
        addresses: BTreeMap::from([
            (
                "maillab.example.net:993".into(),
                "127.0.0.1:35993".parse().unwrap(),
            ),
            (
                "maillab.example.net:465".into(),
                "127.0.0.1:35465".parse().unwrap(),
            ),
            (
                "maillab.example.net:143".into(),
                "127.0.0.1:35143".parse().unwrap(),
            ),
            (
                "maillab.example.net:587".into(),
                "127.0.0.1:35587".parse().unwrap(),
            ),
        ]),
        trust_root_pem: Some(ca),
    })
    .unwrap();
    let protocol = ProtocolTransport::new(connector);
    let user = format!("engine-{}@maillab.example.net", uuid::Uuid::now_v7());
    let credentials = Credentials {
        features: None,
        binding: None,
        user_id: "owner".into(),
        email: user.clone(),
        imap: Login {
            endpoint: Endpoint {
                host: "maillab.example.net".into(),
                port: 993,
                tls: TlsMode::Implicit,
                username: user.clone(),
            },
            password: Secret("pass".into()),
        },
        smtp: Login {
            endpoint: Endpoint {
                host: "maillab.example.net".into(),
                port: 465,
                tls: TlsMode::Implicit,
                username: user.clone(),
            },
            password: Secret("pass".into()),
        },
    };
    protocol.verify(&credentials).await.unwrap();
    let mut session = protocol.imap(&credentials.imap).await.unwrap();
    session.create("Archive").await.unwrap();
    let mime = format!(
        "From: {user}\r\nTo: recipient@example.net\r\nMessage-ID: <{}@maillab.example.net>\r\nSubject: isolated\r\n\r\nPrivate source",
        uuid::Uuid::now_v7()
    );
    session
        .append("INBOX", None, None, mime.as_bytes())
        .await
        .unwrap();
    session.logout().await.unwrap();
    let snapshot = lab_snapshot(&protocol, &credentials).await.unwrap();
    let inbox = snapshot
        .iter()
        .find(|f| f.folder.role == FolderRole::Inbox)
        .unwrap();
    assert_eq!(inbox.messages.len(), 1);
    let message = &inbox.messages[0];
    let source = protocol
        .source(
            &credentials,
            &inbox.path,
            UidValidity::new(inbox.uid_validity).unwrap(),
            Uid::new(message.uid).unwrap(),
        )
        .await
        .unwrap();
    assert!(
        String::from_utf8(source)
            .unwrap()
            .contains("Private source")
    );
    protocol
        .apply(
            &credentials,
            &inbox.path,
            UidValidity::new(inbox.uid_validity).unwrap(),
            Uid::new(message.uid).unwrap(),
            RemoteAction::Flag {
                flag: "\\Seen".into(),
                enabled: true,
            },
        )
        .await
        .unwrap();
    if let Some(modseq) = message.modseq {
        assert!(matches!(
            protocol
                .apply(
                    &credentials,
                    &inbox.path,
                    UidValidity::new(inbox.uid_validity).unwrap(),
                    Uid::new(message.uid).unwrap(),
                    RemoteAction::IfUnchanged {
                        modseq: ModSeq::new(modseq).unwrap(),
                        action: Box::new(RemoteAction::Flag {
                            flag: "\\Flagged".into(),
                            enabled: true
                        })
                    }
                )
                .await,
            Err(ApplyError::Uncertain(Error::Conflict))
        ));
    }
    protocol
        .apply(
            &credentials,
            &inbox.path,
            UidValidity::new(inbox.uid_validity).unwrap(),
            Uid::new(message.uid).unwrap(),
            RemoteAction::Move("Archive".into()),
        )
        .await
        .unwrap();
    let moved = lab_snapshot(&protocol, &credentials).await.unwrap();
    assert_eq!(
        moved
            .iter()
            .find(|f| f.folder.role == FolderRole::Inbox)
            .unwrap()
            .messages
            .len(),
        0
    );
    assert_eq!(
        moved
            .iter()
            .find(|f| f.folder.role == FolderRole::Archive)
            .unwrap()
            .messages
            .len(),
        1
    );
    let mut other = credentials.clone();
    other.email = format!("other-{}@maillab.example.net", uuid::Uuid::now_v7());
    other.imap.endpoint.username = other.email.clone();
    other.smtp.endpoint.username = other.email.clone();
    let isolated = lab_snapshot(&protocol, &other).await.unwrap();
    assert!(isolated.iter().all(|f| f.messages.is_empty()));
    assert_eq!(
        protocol
            .submit(
                &credentials,
                &user,
                &["recipient@example.net".into()],
                mime.as_bytes(),
                tokio::time::Instant::now() + SUBMISSION_PRE_BODY_BUDGET,
                &mut crate::outbound::protocol::test::fence::TestFence::default(),
            )
            .await
            .unwrap()
            .outcome,
        SubmissionOutcome::Accepted
    );
    let mut starttls = credentials;
    starttls.imap.endpoint.port = 143;
    starttls.imap.endpoint.tls = TlsMode::StartTls;
    starttls.smtp.endpoint.port = 587;
    starttls.smtp.endpoint.tls = TlsMode::StartTls;
    protocol.verify(&starttls).await.unwrap();
}

#[test]
fn excessively_nested_mime_is_rejected_without_recursing_through_the_entire_source() {
    let mut source = String::new();
    for depth in 0..150 {
        source.push_str(&format!(
            "Content-Type: multipart/mixed; boundary=boundary{depth:03}_end\r\n\r\n--boundary{depth:03}_end\r\n"
        ));
    }
    source.push_str("Content-Type: text/plain\r\n\r\nend\r\n");
    for depth in (0..150).rev() {
        source.push_str(&format!("\r\n--boundary{depth:03}_end--\r\n"));
    }
    assert!(mailparse::parse_mail(source.as_bytes()).is_err());
}

#[tokio::test]
#[ignore = "requires docker/imap-lab running with generated trust root"]
async fn smtp_pool_reuses_one_connection_but_never_another_binding() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let proxy_address = listener.local_addr().unwrap();
    let connections = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let counted = connections.clone();
    let cancellation = tokio_util::sync::CancellationToken::new();
    let stopped = cancellation.clone();
    let tasks = tokio_util::task::TaskTracker::new();
    let forwards = tasks.clone();
    tasks.spawn(async move {
        loop {
            let (mut inbound, _) = tokio::select! {
                _ = stopped.cancelled() => break,
                accepted = listener.accept() => accepted.unwrap(),
            };
            let number = counted.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
            if number > 0 {
                drop(inbound);
                continue;
            }
            let done = stopped.clone();
            forwards.spawn(async move {
                let mut upstream = tokio::net::TcpStream::connect("127.0.0.1:35465")
                    .await
                    .unwrap();
                tokio::select! {
                    _ = done.cancelled() => {},
                    _ = tokio::io::copy_bidirectional(&mut inbound, &mut upstream) => {},
                }
            });
        }
    });
    let ca = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docker/imap-lab/generated/ca.pem"),
    )
    .unwrap();
    let protocol = ProtocolTransport::new(
        Connector::new(LocalEndpoints {
            addresses: BTreeMap::from([(
                "maillab.example.net:465".into(),
                proxy_address.to_string(),
            )]),
            trust_root_pem: Some(ca),
        })
        .unwrap(),
    );
    let binding = Binding {
        link_id: uuid::Uuid::now_v7(),
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    let owner = format!("pool-{}@maillab.example.net", uuid::Uuid::now_v7());
    let credentials = Credentials {
        features: None,
        binding: Some(binding),
        user_id: "owner".into(),
        email: owner.clone(),
        imap: Login {
            endpoint: Endpoint {
                host: "maillab.example.net".into(),
                port: 993,
                tls: TlsMode::Implicit,
                username: owner.clone(),
            },
            password: Secret("pass".into()),
        },
        smtp: Login {
            endpoint: Endpoint {
                host: "maillab.example.net".into(),
                port: 465,
                tls: TlsMode::Implicit,
                username: owner.clone(),
            },
            password: Secret("pass".into()),
        },
    };
    for n in 0..2 {
        let mime = format!(
            "From: {owner}\r\nTo: recipient@example.net\r\nMessage-ID: <{n}.{}@maillab.example.net>\r\nSubject: pool\r\n\r\nTest",
            binding.link_id
        );
        assert_eq!(
            protocol
                .submit(
                    &credentials,
                    &owner,
                    &["recipient@example.net".into()],
                    mime.as_bytes(),
                    tokio::time::Instant::now() + SUBMISSION_PRE_BODY_BUDGET,
                    &mut crate::outbound::protocol::test::fence::TestFence::default(),
                )
                .await
                .unwrap()
                .outcome,
            SubmissionOutcome::Accepted
        );
    }
    assert_eq!(connections.load(std::sync::atomic::Ordering::Acquire), 1);
    let mut other = credentials.clone();
    other.binding = Some(Binding {
        link_id: uuid::Uuid::now_v7(),
        ..binding
    });
    assert!(
        protocol
            .submit(
                &other,
                &owner,
                &["recipient@example.net".into()],
                b"From: test@example.net\r\n\r\nprivate",
                tokio::time::Instant::now() + SUBMISSION_PRE_BODY_BUDGET,
                &mut crate::outbound::protocol::test::fence::TestFence::default(),
            )
            .await
            .is_err()
    );
    assert_eq!(connections.load(std::sync::atomic::Ordering::Acquire), 2);
    protocol.disconnect(binding).await.unwrap();
    cancellation.cancel();
    tasks.close();
    tokio::time::timeout(Duration::from_secs(5), tasks.wait())
        .await
        .unwrap();
}

mod fault;

#[tokio::test]
#[ignore = "requires docker/imap-lab running with generated trust root"]
async fn real_smtp_temporary_and_permanent_refusals_do_not_submit_data() {
    for (code, expected) in [
        (451, Error::ConnectionUnavailable),
        (554, Error::SendRejected),
    ] {
        let proxy = fault::Proxy::start(fault::Fault::RejectData(code)).await;
        let protocol = proxy.transport();
        let owner = format!("refusal-{}@maillab.example.net", uuid::Uuid::now_v7());
        let credentials = Credentials {
            features: None,
            binding: Some(Binding {
                link_id: uuid::Uuid::now_v7(),
                sync_generation: SyncGeneration::new(1),
                grant_generation: GrantGeneration::new(1),
            }),
            user_id: "owner".into(),
            email: owner.clone(),
            imap: Login {
                endpoint: Endpoint {
                    host: "maillab.example.net".into(),
                    port: 993,
                    tls: TlsMode::Implicit,
                    username: owner.clone(),
                },
                password: Secret("pass".into()),
            },
            smtp: Login {
                endpoint: Endpoint {
                    host: "maillab.example.net".into(),
                    port: 465,
                    tls: TlsMode::Implicit,
                    username: owner.clone(),
                },
                password: Secret("pass".into()),
            },
        };
        assert_eq!(
            protocol
                .submit(
                    &credentials,
                    &owner,
                    &["recipient@example.net".into()],
                    b"From: sender@example.net\r\n\r\nRefused",
                    tokio::time::Instant::now() + SUBMISSION_PRE_BODY_BUDGET,
                    &mut crate::outbound::protocol::test::fence::TestFence::default(),
                )
                .await
                .unwrap_err(),
            expected
        );
        assert_eq!(proxy.accepted.load(std::sync::atomic::Ordering::Acquire), 0);
        proxy.close().await;
    }
}

struct FixedCredentials(Credentials);
#[async_trait::async_trait]
impl CredentialCipher for FixedCredentials {
    async fn encrypt(&self, _: uuid::Uuid, _: &str, _: &Credentials) -> Result<Vec<u8>, Error> {
        Err(Error::Invalid)
    }
    async fn decrypt(&self, _: uuid::Uuid, _: &str, _: &[u8]) -> Result<Credentials, Error> {
        Ok(self.0.clone())
    }
}

#[tokio::test]
#[ignore = "requires docker/imap-lab running with generated trust root"]
async fn lost_real_smtp_final_reply_is_unknown_and_a_restarted_engine_never_retransmits() {
    use crate::domain::{
        models::DraftInput,
        service::{Engine, test::MemoryRepository},
    };
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    };
    let proxy = fault::Proxy::start(fault::Fault::LoseFinal).await;
    let repository = Arc::new(MemoryRepository {
        fingerprint_calls: Default::default(),
        fingerprint_failure: Default::default(),
        revision: Default::default(),
        scoped_acquire_errors: Default::default(),
        state: Mutex::new(AccountState::default()),
        saved_unknown: AtomicBool::new(false),
        unreadable: Default::default(),
        largest_range: Default::default(),
        stale: Default::default(),
        fenced_health_saves: Default::default(),
        admissions: Default::default(),
        verification_failures: Default::default(),
        command_leases: None,
        owner_available: AtomicBool::new(true),
        owner_claims: std::sync::atomic::AtomicU32::new(0),
        owner_gate: std::sync::Mutex::new(None),
        owner_errors: std::sync::atomic::AtomicU32::new(0),
        renewal: Default::default(),
        releases: std::sync::atomic::AtomicU32::new(0),
        acquire_gate: None,
        fail_projected_saves: Default::default(),
    });
    let binding = Binding {
        link_id: uuid::Uuid::now_v7(),
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    let owner = format!("lost-final-{}@maillab.example.net", binding.link_id);
    let credentials = Credentials {
        features: None,
        binding: Some(binding),
        user_id: "owner".into(),
        email: owner.clone(),
        imap: Login {
            endpoint: Endpoint {
                host: "maillab.example.net".into(),
                port: 993,
                tls: TlsMode::Implicit,
                username: owner.clone(),
            },
            password: Secret("pass".into()),
        },
        smtp: Login {
            endpoint: Endpoint {
                host: "maillab.example.net".into(),
                port: 465,
                tls: TlsMode::Implicit,
                username: owner.clone(),
            },
            password: Secret("pass".into()),
        },
    };
    let cipher = Arc::new(FixedCredentials(credentials));
    let engine = Engine::new_for_test(
        crate::domain::service::VerificationScopeKey::derive("synthetic-test-auth-key").unwrap(),
        repository.clone(),
        cipher.clone(),
        Arc::new(proxy.transport()),
        tokio_util::task::TaskTracker::new(),
        tokio_util::sync::CancellationToken::new(),
    );
    let correlation = uuid::Uuid::now_v7();
    let input = DraftInput {
        correlation,
        revision: 1,
        reply_to: None,
        content: serde_json::json!(
        {
            "message_id": format!("{correlation}@example.net"),
            "message": {
                "link_id": binding.link_id,
                "subject": format!("lost-final-{correlation}"),
                "to": [
                    {
                        "email": "recipient@example.net",
                        "name": null,
                        "photo_url": null
                    }
                ],
                "body_text": "only once"
            },
            "from": {
                "email": owner,
                "name": null,
                "photo_url": null
            },
            "parent_message_id": null,
            "references": null
        }
        ),
    };
    let draft: Draft = engine
        .create_draft(binding, OperationClass::Interactive, input)
        .await
        .unwrap();
    assert_eq!(
        engine
            .submit_untracked(binding, OperationClass::Interactive, &draft.id)
            .await
            .unwrap(),
        SubmissionOutcome::Unknown
    );
    assert_eq!(proxy.accepted.load(Ordering::Acquire), 1);
    let restarted = Engine::new_for_test(
        crate::domain::service::VerificationScopeKey::derive("synthetic-test-auth-key").unwrap(),
        repository,
        cipher,
        Arc::new(proxy.transport()),
        tokio_util::task::TaskTracker::new(),
        tokio_util::sync::CancellationToken::new(),
    );
    assert_eq!(
        restarted
            .submit_untracked(binding, OperationClass::Interactive, &draft.id)
            .await
            .unwrap(),
        SubmissionOutcome::Unknown
    );
    assert_eq!(proxy.connections.load(Ordering::Acquire), 1);
    proxy.close().await;
}

#[tokio::test]
#[ignore = "requires optional docker/imap-lab Stalwart profile"]
async fn real_stalwart_roundtrip_preserves_source_flags_move_and_sent_copy() {
    let ca = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docker/imap-lab/generated/ca.pem"),
    )
    .unwrap();
    let protocol = ProtocolTransport::new(
        Connector::new(LocalEndpoints {
            addresses: BTreeMap::from([
                (
                    "maillab.example.net:993".into(),
                    "127.0.0.1:36993".parse().unwrap(),
                ),
                (
                    "maillab.example.net:465".into(),
                    "127.0.0.1:36465".parse().unwrap(),
                ),
            ]),
            trust_root_pem: Some(ca),
        })
        .unwrap(),
    );
    let user = "stalwart-alice@example.net";
    let credentials = Credentials {
        features: None,
        binding: None,
        user_id: "stalwart-owner".into(),
        email: user.into(),
        imap: Login {
            endpoint: Endpoint {
                host: "maillab.example.net".into(),
                port: 993,
                tls: TlsMode::Implicit,
                username: user.into(),
            },
            password: Secret("lab-mail-pass".into()),
        },
        smtp: Login {
            endpoint: Endpoint {
                host: "maillab.example.net".into(),
                port: 465,
                tls: TlsMode::Implicit,
                username: user.into(),
            },
            password: Secret("lab-mail-pass".into()),
        },
    };
    protocol.verify(&credentials).await.unwrap();
    let unique = uuid::Uuid::now_v7();
    let destination = format!("Archive-{unique}");
    let mut session = protocol.imap(&credentials.imap).await.unwrap();
    session.create(&destination).await.unwrap();
    let source = format!(
        "From: {user}\r\nTo: stalwart-bob@example.net\r\nMessage-ID: <{unique}@example.net>\r\nSubject: interoperability\r\n\r\nReal Stalwart source {unique}"
    );
    session
        .append("INBOX", None, None, source.as_bytes())
        .await
        .unwrap();
    session.logout().await.unwrap();
    let snapshot = lab_snapshot(&protocol, &credentials).await.unwrap();
    let inbox = snapshot
        .iter()
        .find(|f| f.folder.role == FolderRole::Inbox)
        .unwrap();
    let message = inbox
        .messages
        .iter()
        .find(|m| String::from_utf8_lossy(&m.mime).contains(&unique.to_string()))
        .unwrap();
    let fetched = protocol
        .source(
            &credentials,
            &inbox.path,
            UidValidity::new(inbox.uid_validity).unwrap(),
            Uid::new(message.uid).unwrap(),
        )
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&fetched).contains(&format!("Real Stalwart source {unique}")));
    protocol
        .apply(
            &credentials,
            &inbox.path,
            UidValidity::new(inbox.uid_validity).unwrap(),
            Uid::new(message.uid).unwrap(),
            RemoteAction::Flag {
                flag: "\\Seen".into(),
                enabled: true,
            },
        )
        .await
        .unwrap();
    let receipt = protocol
        .apply(
            &credentials,
            &inbox.path,
            UidValidity::new(inbox.uid_validity).unwrap(),
            Uid::new(message.uid).unwrap(),
            RemoteAction::Move(destination.clone()),
        )
        .await
        .unwrap();
    assert!(receipt.destination_uid.is_some());
    let moved = lab_snapshot(&protocol, &credentials).await.unwrap();
    let target = moved.iter().find(|f| f.path == destination).unwrap();
    assert!(
        target
            .messages
            .iter()
            .any(|m| m.flags.iter().any(|f| f == "\\Seen")
                && String::from_utf8_lossy(&m.mime).contains(&unique.to_string()))
    );
    assert_eq!(
        protocol
            .submit(
                &credentials,
                user,
                &["stalwart-bob@example.net".into()],
                source.as_bytes(),
                tokio::time::Instant::now() + SUBMISSION_PRE_BODY_BUDGET,
                &mut crate::outbound::protocol::test::fence::TestFence::default(),
            )
            .await
            .unwrap()
            .outcome,
        SubmissionOutcome::Accepted
    );
    protocol
        .save_sent(
            &credentials,
            &format!("{unique}@example.net"),
            source.as_bytes(),
            Some(&mut fence::TestGate::default()),
        )
        .await
        .unwrap();
    protocol
        .save_sent(
            &credentials,
            &format!("{unique}@example.net"),
            source.as_bytes(),
            Some(&mut fence::TestGate::default()),
        )
        .await
        .unwrap();
    let after = lab_snapshot(&protocol, &credentials).await.unwrap();
    let sent = after
        .iter()
        .find(|f| f.folder.role == FolderRole::Sent)
        .unwrap();
    assert_eq!(
        sent.messages
            .iter()
            .filter(|m| String::from_utf8_lossy(&m.mime).contains(&unique.to_string()))
            .count(),
        1
    );
}

mod gmail;

#[tokio::test]
#[ignore = "requires docker/imap-lab running with generated trust root"]
async fn imap_spare_connection_reuses_only_the_same_binding_and_disconnect_evicts_it() {
    use std::sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    };
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let connections = Arc::new(AtomicU32::new(0));
    let recorded = connections.clone();
    let stop = tokio_util::sync::CancellationToken::new();
    let stopped = stop.clone();
    let tasks = tokio_util::task::TaskTracker::new();
    let children = tasks.clone();
    tasks.spawn(async move {
        loop {
            let (mut client, _) = tokio::select! {
                _ = stopped.cancelled() => return,
                s = listener.accept() => s.unwrap(),
            };
            recorded.fetch_add(1, Ordering::AcqRel);
            let done = stopped.clone();
            children.spawn(async move {
                let mut upstream = tokio::net::TcpStream::connect("127.0.0.1:35993")
                    .await
                    .unwrap();
                tokio::select! {
                    _ = done.cancelled() => {},
                    _ = tokio::io::copy_bidirectional(&mut client, &mut upstream) => {},
                }
            });
        }
    });
    let ca = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docker/imap-lab/generated/ca.pem"),
    )
    .unwrap();
    let protocol = ProtocolTransport::new(
        Connector::new(LocalEndpoints {
            addresses: BTreeMap::from([("maillab.example.net:993".into(), address.to_string())]),
            trust_root_pem: Some(ca),
        })
        .unwrap(),
    );
    let binding = Binding {
        link_id: uuid::Uuid::now_v7(),
        sync_generation: SyncGeneration::new(1),
        grant_generation: GrantGeneration::new(1),
    };
    let user = format!("imap-pool-{}@example.net", binding.link_id);
    let login = Login {
        endpoint: Endpoint {
            host: "maillab.example.net".into(),
            port: 993,
            tls: TlsMode::Implicit,
            username: user.clone(),
        },
        password: Secret("pass".into()),
    };
    let mut credentials = Credentials {
        features: None,
        binding: Some(binding),
        user_id: "owner".into(),
        email: user,
        imap: login.clone(),
        smtp: login,
    };
    for _ in 0..2 {
        let mut command = protocol.command_session(&credentials).await.unwrap();
        command.select("INBOX").await.unwrap();
        protocol.return_command(&credentials, command).await;
    }
    assert_eq!(connections.load(Ordering::Acquire), 1);
    credentials.binding = Some(Binding {
        grant_generation: GrantGeneration::new(2),
        ..binding
    });
    let mut command = protocol.command_session(&credentials).await.unwrap();
    command.select("INBOX").await.unwrap();
    protocol.return_command(&credentials, command).await;
    assert_eq!(connections.load(Ordering::Acquire), 2);
    protocol
        .disconnect(credentials.binding.unwrap())
        .await
        .unwrap();
    let command = protocol.command_session(&credentials).await.unwrap();
    drop(command);
    assert_eq!(connections.load(Ordering::Acquire), 3);
    stop.cancel();
    tasks.close();
    tokio::time::timeout(Duration::from_secs(5), tasks.wait())
        .await
        .unwrap();
}

mod scale;
