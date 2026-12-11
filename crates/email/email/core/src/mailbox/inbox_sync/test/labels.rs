use super::fakes::{Call, LINK, THREAD, input, label, make_service};
use super::*;
use email_api_client_core::models::{EmailApiError, RateLimitOrigin};

fn operation() -> InboxSyncOperation {
    InboxSyncOperation::UpdateLabels(UpdateLabelsPayload {
        provider_message_id: "message-1".into(),
    })
}

fn events(calls: &[Call]) -> Vec<&serde_json::Value> {
    calls
        .iter()
        .filter_map(|call| match call {
            Call::Event(event) => Some(event),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn a_missing_database_message_queues_the_exact_upsert_and_is_terminal() {
    for queue_fails in [false, true] {
        let (service, fake) = make_service(true);
        fake.0.lock().unwrap().message = None;
        if queue_fails {
            fake.0.lock().unwrap().failures.push(("enqueue", 1));
        }
        let (delete, error) = failure(service.process(Ok(input(operation()))).await);
        assert!(delete);
        assert_eq!(
            error.reason,
            if queue_fails {
                FailureReason::SqsEnqueueFailed
            } else {
                FailureReason::MessageNotFoundInDatabase
            }
        );
        assert!(format!("{:#}", error.source).starts_with("remove_labels: "));
        assert_eq!(
            fake.calls(),
            vec![
                Call::Link,
                Call::Message,
                Call::Enqueue(
                    false,
                    serde_json::to_value(input(InboxSyncOperation::UpsertMessage(
                        UpsertMessagePayload {
                            provider_message_id: "message-1".into()
                        }
                    )))
                    .unwrap()
                )
            ]
        );
    }
}

#[tokio::test]
async fn the_provider_read_stays_between_pending_reads_even_when_it_fails_or_returns_none() {
    for value in [Ok(None), Err(EmailApiError::Forbidden)] {
        let (service, fake) = make_service(false);
        fake.0.lock().unwrap().provider = value.clone();
        let result = service.process(Ok(input(operation()))).await;
        assert_eq!(
            fake.calls(),
            vec![
                Call::Link,
                Call::Message,
                Call::Labels,
                Call::Pending,
                Call::Provider,
                Call::Pending
            ]
        );
        match value {
            Ok(None) => assert!(matches!(result, InboxSyncDisposition::DoneDelete)),
            Err(_) => assert!(failure(result).0),
            _ => unreachable!(),
        }
    }
}

#[tokio::test]
async fn each_provider_error_preserves_primary_retry_routing_and_reason() {
    let errors = vec![
        (
            EmailApiError::RateLimited {
                retry_after: None,
                origin: RateLimitOrigin::Local,
            },
            true,
            FailureReason::GmailApiRateLimited,
        ),
        (
            EmailApiError::RateLimited {
                retry_after: None,
                origin: RateLimitOrigin::Provider { concurrency: false },
            },
            true,
            FailureReason::GmailApiRateLimited,
        ),
        (
            EmailApiError::RateLimited {
                retry_after: None,
                origin: RateLimitOrigin::Provider { concurrency: true },
            },
            true,
            FailureReason::GmailApiRateLimited,
        ),
        (
            EmailApiError::Transient {
                message: "unavailable".into(),
            },
            false,
            FailureReason::GmailApiFailed,
        ),
        (
            EmailApiError::CredentialsUnavailable {
                message: "credentials".into(),
            },
            false,
            FailureReason::GmailApiFailed,
        ),
        (
            EmailApiError::AuthRequired,
            false,
            FailureReason::AccessTokenFetchFailed,
        ),
        (
            EmailApiError::OutdatedCursor,
            false,
            FailureReason::OutdatedHistoryId,
        ),
        (
            EmailApiError::Forbidden,
            false,
            FailureReason::GmailApiFailed,
        ),
        (
            EmailApiError::NotFound,
            false,
            FailureReason::GmailApiFailed,
        ),
        (
            EmailApiError::Conflict,
            false,
            FailureReason::GmailApiFailed,
        ),
        (
            EmailApiError::SendRejected {
                reason: email_api_client_core::models::SendRejectionReason::ProviderRejected,
                refusal: None,
                message: "rejected".into(),
            },
            false,
            FailureReason::GmailApiFailed,
        ),
        (
            EmailApiError::Permanent {
                message: "permanent".into(),
            },
            false,
            FailureReason::GmailApiFailed,
        ),
    ];
    for retry in [false, true] {
        for (provider_error, rate_limited, reason) in &errors {
            let (service, fake) = make_service(retry);
            fake.0.lock().unwrap().provider = Err(provider_error.clone());
            let (delete, error) = failure(service.process(Ok(input(operation()))).await);
            assert_eq!(
                delete,
                if *rate_limited {
                    !retry
                } else {
                    !matches!(
                        provider_error,
                        EmailApiError::Transient { .. }
                            | EmailApiError::CredentialsUnavailable { .. }
                    )
                }
            );
            assert_eq!(error.reason, *reason);
            assert_eq!(
                format!("{:#}", error.source),
                format!("remove_labels: {provider_error}")
            );
            let queued = fake
                .calls()
                .into_iter()
                .filter(|call| matches!(call, Call::Enqueue(..)))
                .collect::<Vec<_>>();
            assert_eq!(
                queued,
                if *rate_limited && !retry {
                    vec![Call::Enqueue(
                        true,
                        serde_json::to_value(input(operation())).unwrap(),
                    )]
                } else {
                    vec![]
                }
            );
        }
    }
}

#[tokio::test]
async fn failed_retry_publication_and_pending_after_failure_override_the_provider_error() {
    for stage in ["enqueue_retry", "pending"] {
        let (service, fake) = make_service(false);
        {
            let mut state = fake.0.lock().unwrap();
            state.provider = Err(EmailApiError::RateLimited {
                retry_after: None,
                origin: RateLimitOrigin::Local,
            });
            state
                .failures
                .push((stage, if stage == "pending" { 2 } else { 1 }));
        }
        let (delete, error) = failure(service.process(Ok(input(operation()))).await);
        assert!(!delete);
        assert_eq!(
            error.reason,
            if stage == "pending" {
                FailureReason::DatabaseQueryFailed
            } else {
                FailureReason::SqsEnqueueFailed
            }
        );
        assert_eq!(
            fake.calls()
                .iter()
                .any(|call| matches!(call, Call::Enqueue(..))),
            stage != "pending"
        );
    }
}

#[tokio::test]
async fn pending_labels_from_either_side_and_unchanged_labels_do_not_publish_or_refresh() {
    for pending in [false, true] {
        let (service, fake) = make_service(false);
        {
            let mut state = fake.0.lock().unwrap();
            state.labels = vec![label("INBOX"), label("LOCAL")];
            if pending {
                state.provider = Ok(Some(vec!["INBOX".into(), "NEW".into()]));
                state
                    .pending
                    .extend([vec!["LOCAL".into()], vec!["NEW".into(), "LOCAL".into()]]);
            } else {
                state.provider = Ok(Some(vec!["INBOX".into(), "LOCAL".into()]));
            }
        }
        assert!(matches!(
            service.process(Ok(input(operation()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        assert_eq!(
            fake.calls(),
            vec![
                Call::Link,
                Call::Message,
                Call::Labels,
                Call::Pending,
                Call::Provider,
                Call::Pending
            ]
        );
    }
}

#[tokio::test]
async fn additions_commit_before_removals_and_events_preserve_fixed_order_and_label_identity() {
    let (service, fake) = make_service(false);
    {
        let mut state = fake.0.lock().unwrap();
        state.labels = vec![label("INBOX"), label("Label_old")];
        state.import.catalog = vec![label("Label_new").into()];
        state.provider = Ok(Some(
            ["TRASH", "SPAM", "UNREAD", "STARRED", "Label_new"]
                .map(str::to_owned)
                .to_vec(),
        ));
    }
    assert!(matches!(
        service.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = fake.calls();
    assert_eq!(
        &calls[7..16],
        &[
            Call::Begin("labels"),
            Call::Add(
                ["TRASH", "SPAM", "UNREAD", "STARRED", "Label_new"]
                    .map(str::to_owned)
                    .to_vec()
            ),
            Call::SetRead(false),
            Call::ThreadUpdate,
            Call::Commit,
            Call::Begin("labels"),
            Call::Remove(vec!["INBOX".into(), "Label_old".into()]),
            Call::ThreadUpdate,
            Call::Commit,
        ]
    );
    let events = events(&calls);
    assert_eq!(
        events
            .iter()
            .map(|event| event["event_type"].as_str().unwrap())
            .collect::<Vec<_>>(),
        vec![
            "email.thread_archived",
            "email.thread_trashed",
            "email.thread_spam_changed",
            "email.thread_read",
            "email.thread_starred",
            "email.thread_labels_updated"
        ]
    );
    assert_eq!(events[0]["metadata"]["archived"], true);
    assert_eq!(events[3]["metadata"]["is_read"], false);
    assert_eq!(
        events[5]["metadata"]["added"][0]["provider_label_id"],
        "Label_new"
    );
    assert!(events[5]["metadata"]["added"][0]["label_id"].is_null());
    assert_eq!(events[5]["metadata"]["removed"][0]["name"], "Label_old");
    assert!(
        events
            .iter()
            .all(|event| event["metadata"]["origin"] == "provider_sync"
                && event["metadata"]["actor"].is_null())
    );
    assert_eq!(calls.last(), Some(&Call::Refresh(false)));
}

#[tokio::test]
async fn removals_mark_read_and_labels_without_their_own_event_reindex_the_thread() {
    for read in [false, true] {
        let (service, fake) = make_service(false);
        {
            let mut state = fake.0.lock().unwrap();
            state.labels = vec![label(if read { "UNREAD" } else { "IMPORTANT" })];
            state.provider = Ok(Some(if read {
                vec![]
            } else {
                ["SENT", "DRAFT", "CATEGORY_PERSONAL"]
                    .map(str::to_owned)
                    .to_vec()
            }));
        }
        assert!(matches!(
            service.process(Ok(input(operation()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        let calls = fake.calls();
        assert_eq!(calls.contains(&Call::SetRead(true)), read);
        let events = events(&calls);
        assert_eq!(events.len(), 1);
        assert_eq!(
            events[0]["event_type"],
            if read {
                "email.thread_read"
            } else {
                "email.threads_reindex_requested"
            }
        );
        if !read {
            assert_eq!(
                events[0]["metadata"],
                serde_json::json!({
                    "link_id": LINK,
                    "owner": "macro|owner@example.com",
                    "thread_ids": [THREAD],
                    "reason": "provider_changed",
                })
            );
        }
        assert_eq!(calls.last(), Some(&Call::Refresh(false)));
    }
}

#[tokio::test]
async fn each_read_and_transaction_failure_keeps_delivery_and_prevents_later_effects() {
    for (stage, nth) in [
        ("message", 1),
        ("labels", 1),
        ("pending", 1),
        ("pending", 2),
        ("begin_labels", 1),
        ("add", 1),
        ("set_read", 1),
        ("update_thread", 1),
        ("commit", 1),
        ("begin_labels", 2),
        ("remove", 1),
        ("set_read", 2),
        ("update_thread", 2),
        ("commit", 2),
    ] {
        let (service, fake) = make_service(false);
        {
            let mut state = fake.0.lock().unwrap();
            state.labels = vec![label("INBOX"), label("UNREAD")];
            // Add STARRED before removing INBOX; read-state cases select their half explicitly.
            state.provider = Ok(Some(vec!["UNREAD".into(), "STARRED".into()]));
            if stage == "set_read" && nth == 2 {
                // The normal diff cannot both add and remove UNREAD; test removal's first call instead.
                state.provider = Ok(Some(vec!["STARRED".into()]));
            }
            state
                .failures
                .push((stage, if stage == "set_read" { 1 } else { nth }));
            if stage == "set_read" && nth == 1 {
                state.labels = vec![label("INBOX")];
            }
        }
        let (delete, error) = failure(service.process(Ok(input(operation()))).await);
        assert!(!delete, "{stage} {nth}");
        assert_eq!(
            error.reason,
            FailureReason::DatabaseQueryFailed,
            "{stage} {nth}"
        );
        assert!(
            !fake
                .calls()
                .iter()
                .any(|call| matches!(call, Call::Event(_) | Call::Refresh(_))),
            "{stage} {nth}"
        );
    }
}

#[tokio::test]
async fn thread_state_overrides_message_flags_and_failed_lookup_uses_label_fallback() {
    for missing in [false, true] {
        let (service, fake) = make_service(false);
        {
            let mut state = fake.0.lock().unwrap();
            state.labels = vec![label("INBOX"), label("UNREAD")];
            state.provider = Ok(Some(vec![]));
            if missing {
                state.failures.push(("thread", 1));
            } else {
                state.thread = Some(email_types::service::thread::Thread {
                    db_id: THREAD,
                    provider_id: None,
                    link_id: LINK,
                    inbox_visible: true,
                    is_read: false,
                    latest_inbound_message_ts: None,
                    latest_outbound_message_ts: None,
                    latest_non_spam_message_ts: None,
                    created_at: Default::default(),
                    updated_at: Default::default(),
                    messages: vec![],
                });
            }
        }
        assert!(matches!(
            service.process(Ok(input(operation()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        let calls = fake.calls();
        let events = events(&calls);
        assert_eq!(events[0]["metadata"]["archived"], missing);
        assert_eq!(events[1]["metadata"]["is_read"], missing);
        assert_eq!(calls.last(), Some(&Call::Refresh(false)));
    }
}

#[tokio::test]
async fn broker_errors_are_best_effort_and_a_resynced_duplicate_has_no_new_effects() {
    let (service, fake) = make_service(false);
    fake.0.lock().unwrap().failures.push(("event", 1));
    assert!(matches!(
        service.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert_eq!(fake.calls().last(), Some(&Call::Refresh(false)));
    {
        let mut state = fake.0.lock().unwrap();
        state.labels = vec![label("INBOX"), label("UNREAD")];
        state.calls.clear();
    }
    assert!(matches!(
        service.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert!(
        !fake
            .calls()
            .iter()
            .any(|call| matches!(call, Call::Event(_) | Call::Refresh(_)))
    );
}

#[tokio::test]
async fn reverse_provider_changes_publish_false_flags_and_the_removed_user_label() {
    let (service, fake) = make_service(false);
    {
        let mut state = fake.0.lock().unwrap();
        state.labels = ["TRASH", "SPAM", "UNREAD", "STARRED", "Label_old"]
            .into_iter()
            .map(label)
            .collect();
        state.provider = Ok(Some(vec!["INBOX".into()]));
    }
    assert!(matches!(
        service.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = fake.calls();
    assert!(calls.contains(&Call::Add(vec!["INBOX".into()])));
    assert!(calls.contains(&Call::SetRead(true)));
    let events = events(&calls);
    assert_eq!(events.len(), 6);
    assert_eq!(events[0]["metadata"]["archived"], false);
    assert_eq!(events[1]["metadata"]["trashed"], false);
    assert_eq!(events[2]["metadata"]["spam"], false);
    assert_eq!(events[3]["metadata"]["is_read"], true);
    assert_eq!(events[4]["metadata"]["starred"], false);
    assert_eq!(
        events[5]["metadata"]["removed"][0]["provider_label_id"],
        "Label_old"
    );
    assert_eq!(events[5]["metadata"]["added"], serde_json::json!([]));
}

#[tokio::test]
async fn labels_the_thread_gained_are_reported_on_the_label_event() {
    let gained = Uuid::from_u128(0x99);
    for (case, gained_labels) in [("gained", vec![gained]), ("already on the thread", vec![])] {
        let (service, fake) = make_service(false);
        {
            let mut state = fake.0.lock().unwrap();
            state.provider = Ok(Some(vec!["INBOX".into(), "Label_1".into()]));
            state.gained_labels = gained_labels.clone();
        }
        service.process(Ok(input(operation()))).await;
        let calls = fake.calls();
        let updated: Vec<_> = events(&calls)
            .into_iter()
            .filter(|event| event["event_type"] == "email.thread_labels_updated")
            .collect();
        assert_eq!(updated.len(), 1, "{case}");
        let metadata = &updated[0]["metadata"];
        assert_eq!(metadata["origin"], "provider_sync", "{case}");
        assert_eq!(
            metadata.get("labels_gained").cloned().unwrap_or_default(),
            if gained_labels.is_empty() {
                serde_json::Value::Null
            } else {
                serde_json::json!(gained_labels)
            },
            "{case}"
        );
        assert_eq!(
            metadata["message_id"],
            serde_json::json!(super::fakes::MESSAGE),
            "{case}"
        );
    }
}

#[tokio::test]
async fn a_gain_is_reported_when_the_removal_after_it_fails() {
    let gained = Uuid::from_u128(0x99);
    let (service, fake) = make_service(false);
    {
        let mut state = fake.0.lock().unwrap();
        state.provider = Ok(Some(vec!["Label_1".into()]));
        state.gained_labels = vec![gained];
        state.failures.push(("remove", 1));
    }
    service.process(Ok(input(operation()))).await;
    let calls = fake.calls();
    let updated: Vec<_> = events(&calls)
        .into_iter()
        .filter(|event| event["event_type"] == "email.thread_labels_updated")
        .collect();
    assert_eq!(updated.len(), 1);
    assert_eq!(
        updated[0]["metadata"]["labels_gained"],
        serde_json::json!([gained])
    );
    assert_eq!(updated[0]["metadata"]["removed"], serde_json::json!([]));
}

fn import_names(calls: &[Call]) -> Vec<&'static str> {
    calls
        .iter()
        .filter_map(|call| match call {
            Call::Import(name, _) => Some(*name),
            _ => None,
        })
        .collect()
}

fn gains(
    service_labels: &[&str],
    stored_catalog: &[&str],
) -> (
    super::fakes::Fake,
    InboxSyncService<
        super::fakes::Fake,
        super::fakes::Fake,
        super::fakes::Fake,
        super::fakes::Fake,
        super::fakes::Fake,
    >,
) {
    let (service, fake) = make_service(false);
    {
        let mut state = fake.0.lock().unwrap();
        state.labels = vec![label("INBOX")];
        state.import.catalog = stored_catalog.iter().map(|id| label(id).into()).collect();
        state.import.provider_catalog = Ok(vec![label("Label_new").into()]);
        state.provider = Ok(Some(
            service_labels.iter().map(|id| (*id).to_owned()).collect(),
        ));
    }
    (fake, service)
}

// When this fails, a label made in Gmail after the last catalog refresh is
// dropped from the message that first carries it.
#[tokio::test]
async fn a_gained_label_the_stored_catalog_lacks_is_read_from_gmail_before_it_is_added() {
    let (fake, service) = gains(&["INBOX", "Label_new"], &["INBOX"]);
    assert!(matches!(
        service.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = fake.calls();
    let names = import_names(&calls);
    assert!(names.contains(&"provider_catalog"), "{names:?}");
    let upsert = calls
        .iter()
        .position(|call| matches!(call, Call::Import("upsert_catalog", _)))
        .expect("the new label is stored");
    let added = calls
        .iter()
        .position(|call| matches!(call, Call::Add(_)))
        .expect("the label is added");
    assert!(upsert < added);
    let announced = calls
        .iter()
        .position(|call| matches!(call, Call::Import("refresh_catalog", _)))
        .expect("open tabs read the catalog again");
    assert!(upsert < announced);
}

#[tokio::test]
async fn known_or_system_labels_never_read_gmails_catalog() {
    for (gmail, stored) in [
        (&["INBOX", "Label_new"][..], &["INBOX", "Label_new"][..]),
        (&["INBOX", "UNREAD", "CATEGORY_UPDATES"][..], &["INBOX"][..]),
    ] {
        let (fake, service) = gains(gmail, stored);
        assert!(matches!(
            service.process(Ok(input(operation()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        assert!(!import_names(&fake.calls()).contains(&"provider_catalog"));
    }
}

#[tokio::test]
async fn a_rate_limited_catalog_read_for_a_new_label_requeues_the_update_and_adds_nothing() {
    let (fake, service) = gains(&["INBOX", "Label_new"], &["INBOX"]);
    fake.0.lock().unwrap().import.provider_catalog = Err(EmailApiError::RateLimited {
        retry_after: None,
        origin: RateLimitOrigin::Local,
    });
    let (delete, _) = failure(service.process(Ok(input(operation()))).await);
    assert!(delete);
    let calls = fake.calls();
    assert!(
        calls
            .iter()
            .any(|call| matches!(call, Call::Enqueue(true, _)))
    );
    assert!(!calls.iter().any(|call| matches!(call, Call::Add(_))));
}

// When this fails, every message carrying an id Gmail no longer lists reads
// Gmail's whole label list again.
#[tokio::test]
async fn an_id_a_fresh_read_lacked_is_remembered_and_not_read_again() {
    let (fake, service) = gains(&["INBOX", "Label_gone"], &["INBOX"]);
    assert!(matches!(
        service.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert!(import_names(&fake.calls()).contains(&"provider_catalog"));
    assert_eq!(fake.0.lock().unwrap().import.unlisted, ["Label_gone"]);

    {
        // The insert skipped the id, so the message gains it again.
        let mut state = fake.0.lock().unwrap();
        state.calls.clear();
        state.labels = vec![label("INBOX")];
    }
    assert!(matches!(
        service.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let names = import_names(&fake.calls());
    assert!(names.contains(&"unlisted_labels"), "{names:?}");
    assert!(!names.contains(&"provider_catalog"), "{names:?}");
}

#[tokio::test]
async fn a_label_made_within_the_window_is_still_read_beside_a_remembered_one() {
    let (fake, service) = gains(&["INBOX", "Label_gone", "Label_new"], &["INBOX"]);
    fake.0.lock().unwrap().import.unlisted = vec!["Label_gone".into()];
    assert!(matches!(
        service.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = fake.calls();
    assert!(import_names(&calls).contains(&"provider_catalog"));
    assert!(calls.iter().any(|call| matches!(
        call,
        Call::Import("upsert_catalog", labels) if labels.to_string().contains("Label_new")
    )));
    assert_eq!(fake.0.lock().unwrap().import.unlisted, ["Label_gone"]);
}

#[tokio::test]
async fn without_the_remembered_ids_gmails_catalog_is_read() {
    let (fake, service) = gains(&["INBOX", "Label_gone"], &["INBOX"]);
    {
        let mut state = fake.0.lock().unwrap();
        state.import.unlisted = vec!["Label_gone".into()];
        state.failures.push(("unlisted_labels", 1));
    }
    assert!(matches!(
        service.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert!(import_names(&fake.calls()).contains(&"provider_catalog"));
}

// Rename publication retains a durable cursor until every affected page is queued.
use super::fakes::Fake;
use crate::mailbox::{
    MailboxError, MailboxKey,
    label_rename::{
        LabelRefreshLease, LabelRenameAccess, LabelRenameGateway, LabelRenameInbox,
        LabelRenameRecords, LabelRenameService,
    },
    settings::SettingsMailbox,
};

impl LabelRenameAccess for Fake {
    async fn inbox(
        &self,
        _: &MacroUserIdStr<'_>,
        link_id: Uuid,
    ) -> Result<LabelRenameInbox, MailboxError> {
        self.step(
            "rename_access",
            Call::Import("rename_access", serde_json::json!(link_id)),
        )
        .map_err(|_| MailboxError::Stale)?;
        let link = self
            .0
            .lock()
            .unwrap()
            .link
            .clone()
            .ok_or(MailboxError::Stale)?;
        Ok(LabelRenameInbox {
            mailbox: SettingsMailbox {
                key: MailboxKey {
                    link_id,
                    sync_generation: 1,
                    grant_generation: 1,
                },
                provider: link.provider,
            },
            owner: link.macro_id,
        })
    }
}
impl LabelRenameGateway for Fake {
    async fn rename(&self, _: Uuid, id: &str, name: &str) -> Result<(), EmailApiError> {
        self.step(
            "rename",
            Call::Import("rename", serde_json::json!([id, name])),
        )
        .map_err(|_| EmailApiError::Forbidden)
    }
    async fn catalog(
        &self,
        _: Uuid,
    ) -> Result<Vec<email_types::service::label::Label>, EmailApiError> {
        self.0.lock().unwrap().import.provider_catalog.clone()
    }
}
fn rename_service() -> (LabelRenameService<Fake, Fake, Fake, Fake>, Fake) {
    let fake = Fake::new();
    let label = email_types::service::label::Label {
        id: Some(Uuid::from_u128(99)),
        created_at: Default::default(),
        link_id: LINK,
        provider_label_id: "provider-99".into(),
        name: Some("Before".into()),
        type_: Some(email_types::service::label::LabelType::User),
        message_list_visibility: None,
        label_list_visibility: None,
    };
    fake.0.lock().unwrap().import.catalog = vec![label.clone()];
    fake.0.lock().unwrap().import.provider_catalog = Ok(vec![email_types::service::label::Label {
        name: Some("After".into()),
        ..label
    }]);
    (
        LabelRenameService {
            access: fake.clone(),
            repository: fake.clone(),
            gateway: fake.clone(),
            queue: fake.clone(),
        },
        fake,
    )
}

#[tokio::test]
async fn rename_refuses_invalid_names_foreign_labels_and_unsupported_providers_before_writing() {
    for case in ["blank", "control", "foreign", "outlook", "revoked"] {
        let (service, fake) = rename_service();
        if case == "outlook" {
            fake.0.lock().unwrap().link.as_mut().unwrap().provider = UserProvider::Outlook;
        }
        if case == "revoked" {
            fake.0.lock().unwrap().link = None;
        }
        let id = if case == "foreign" {
            Uuid::from_u128(100)
        } else {
            Uuid::from_u128(99)
        };
        let name = match case {
            "blank" => "  ",
            "control" => "bad\nname",
            _ => "After",
        };
        assert!(
            service
                .rename(&super::fakes::link().macro_id, LINK, id, name)
                .await
                .is_err(),
            "{case}"
        );
        assert!(
            !fake
                .calls()
                .iter()
                .any(|call| matches!(call, Call::Import("rename", _))),
            "{case}"
        );
    }
}

#[tokio::test]
async fn rename_does_not_resurrect_a_label_missing_from_the_fresh_provider_catalog() {
    let (service, fake) = rename_service();
    fake.0.lock().unwrap().import.provider_catalog = Ok(vec![]);
    assert!(
        !service
            .rename(
                &super::fakes::link().macro_id,
                LINK,
                Uuid::from_u128(99),
                "After"
            )
            .await
            .unwrap()
    );
    assert!(
        !fake
            .calls()
            .iter()
            .any(|call| matches!(call, Call::Import("delete_catalog", _)))
    );
    assert!(!fake.calls().iter().any(|call| matches!(call, Call::Import("upsert_catalog", labels) if !labels.as_array().unwrap().is_empty())));
}

#[tokio::test]
async fn accepted_rename_recovers_from_provider_read_failure_without_new_mail() {
    let (service, fake) = rename_service();
    let labels = fake.0.lock().unwrap().import.provider_catalog.clone();
    fake.0.lock().unwrap().import.provider_catalog = Err(EmailApiError::Forbidden);
    assert!(
        !service
            .rename(
                &super::fakes::link().macro_id,
                LINK,
                Uuid::from_u128(99),
                "After"
            )
            .await
            .unwrap()
    );
    assert!(fake.0.lock().unwrap().label_refresh.is_some());
    fake.0.lock().unwrap().import.provider_catalog = labels;
    assert!(service.execute_once().await.unwrap());
    assert_eq!(
        fake.0.lock().unwrap().import.catalog[0].name.as_deref(),
        Some("After")
    );
    assert!(service.execute_once().await.unwrap());
    assert!(fake.0.lock().unwrap().label_refresh.is_none());
}

#[tokio::test]
async fn a_large_idle_label_is_published_and_reindexed_in_bounded_durable_pages() {
    let (service, fake) = rename_service();
    fake.0.lock().unwrap().import.labelled_messages = (1..=2_001)
        .map(|id| LabelledMessage {
            message_id: Uuid::from_u128(id),
            thread_id: Uuid::from_u128(id + 10_000),
        })
        .collect();
    assert!(
        service
            .rename(
                &super::fakes::link().macro_id,
                LINK,
                Uuid::from_u128(99),
                "After"
            )
            .await
            .unwrap()
    );
    assert_eq!(
        fake.0.lock().unwrap().import.catalog[0].name.as_deref(),
        Some("After")
    );
    assert!(!import_names(&fake.calls()).contains(&"reindex_queue"));
    for after in [1_000, 2_000] {
        assert!(service.execute_once().await.unwrap());
        assert_eq!(
            fake.0
                .lock()
                .unwrap()
                .label_refresh
                .as_ref()
                .unwrap()
                .0
                .after,
            Uuid::from_u128(after)
        );
    }
    assert!(service.execute_once().await.unwrap());
    assert!(fake.0.lock().unwrap().label_refresh.is_none());
    assert!(!service.execute_once().await.unwrap());
    let sizes: Vec<_> = fake
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            Call::Import("reindex_queue", v) => Some(v[1].as_array().unwrap().len()),
            _ => None,
        })
        .collect();
    assert_eq!(sizes, vec![1_000, 1_000, 1]);
}

#[tokio::test]
async fn failed_queue_keeps_the_cursor_and_failed_work_persistence_is_not_reported_pending() {
    let (service, fake) = rename_service();
    fake.0.lock().unwrap().failures.push(("begin_refresh", 1));
    assert!(
        service
            .rename(
                &super::fakes::link().macro_id,
                LINK,
                Uuid::from_u128(99),
                "After"
            )
            .await
            .is_err()
    );
    assert!(fake.0.lock().unwrap().label_refresh.is_none());
    fake.0.lock().unwrap().failures.push(("reindex_queue", 1));
    fake.0.lock().unwrap().import.labelled_messages = vec![LabelledMessage {
        message_id: Uuid::from_u128(1),
        thread_id: THREAD,
    }];
    assert!(
        service
            .rename(
                &super::fakes::link().macro_id,
                LINK,
                Uuid::from_u128(99),
                "After"
            )
            .await
            .unwrap()
    );
    assert!(service.execute_once().await.is_err());
    assert_eq!(
        fake.0
            .lock()
            .unwrap()
            .label_refresh
            .as_ref()
            .unwrap()
            .0
            .after,
        Uuid::nil()
    );
    assert!(service.execute_once().await.unwrap());
    assert!(fake.0.lock().unwrap().label_refresh.is_none());
}

impl LabelRenameRecords for Fake {
    async fn label(
        &self,
        link: Uuid,
        id: Uuid,
    ) -> Result<Option<email_types::service::label::Label>, MailboxError> {
        self.step(
            "rename_label",
            Call::Import("rename_label", serde_json::json!(id)),
        )
        .map_err(|_| MailboxError::Persistence)?;
        Ok(self
            .0
            .lock()
            .unwrap()
            .import
            .catalog
            .iter()
            .find(|l| l.id == Some(id) && l.link_id == link)
            .cloned())
    }
    async fn messages(
        &self,
        link: Uuid,
        provider_id: &str,
        after: Uuid,
        limit: u16,
    ) -> Result<Vec<LabelledMessage>, MailboxError> {
        InboxSyncCatalog::labelled_messages(self, link, provider_id, after, limit)
            .await
            .map_err(|_| MailboxError::Persistence)
    }
    async fn begin_refresh(
        &self,
        _: &MacroUserIdStr<'_>,
        inbox: &LabelRenameInbox,
        label: &email_types::service::label::Label,
    ) -> Result<LabelRefreshLease, MailboxError> {
        self.step(
            "begin_refresh",
            Call::Import("begin_refresh", serde_json::json!(label.id)),
        )
        .map_err(|_| MailboxError::Persistence)?;
        let mut state = self.0.lock().unwrap();
        let lease = LabelRefreshLease {
            traceparent: crate::trace_context::current(),
            label_id: label.id.unwrap(),
            provider_id: label.provider_label_id.clone(),
            mailbox: inbox.mailbox,
            owner: inbox.owner.clone(),
            revision: state.label_refresh.as_ref().map_or(1, |v| v.0.revision + 1),
            lease_id: Uuid::now_v7(),
            refresh_catalog: true,
            after: Uuid::nil(),
        };
        state.label_refresh = Some((lease.clone(), true));
        Ok(lease)
    }
    async fn claim_refresh(&self) -> Result<Option<LabelRefreshLease>, MailboxError> {
        let mut state = self.0.lock().unwrap();
        let Some((lease, claimed)) = &mut state.label_refresh else {
            return Ok(None);
        };
        if *claimed {
            return Ok(None);
        }
        *claimed = true;
        lease.lease_id = Uuid::now_v7();
        Ok(Some(lease.clone()))
    }
    async fn publish_refresh(
        &self,
        lease: &LabelRefreshLease,
        name: &str,
    ) -> Result<(), MailboxError> {
        let mut state = self.0.lock().unwrap();
        if !state
            .label_refresh
            .as_ref()
            .is_some_and(|(w, _)| w.revision == lease.revision && w.lease_id == lease.lease_id)
        {
            return Err(MailboxError::Stale);
        }
        let label = state
            .import
            .catalog
            .iter_mut()
            .find(|l| l.id == Some(lease.label_id) && l.provider_label_id == lease.provider_id)
            .ok_or(MailboxError::Stale)?;
        label.name = Some(name.into());
        let written = serde_json::json!([label]);
        state.calls.push(Call::Import("upsert_catalog", written));
        let (work, claimed) = state.label_refresh.as_mut().unwrap();
        work.refresh_catalog = false;
        work.after = Uuid::nil();
        *claimed = false;
        Ok(())
    }
    async fn defer_refresh(&self, lease: &LabelRefreshLease) -> Result<(), MailboxError> {
        if let Some((w, claimed)) = &mut self.0.lock().unwrap().label_refresh
            && w.revision == lease.revision
            && w.lease_id == lease.lease_id
        {
            *claimed = false;
        }
        Ok(())
    }
    async fn advance_refresh(
        &self,
        lease: &LabelRefreshLease,
        after: Option<Uuid>,
    ) -> Result<(), MailboxError> {
        let mut state = self.0.lock().unwrap();
        if !state
            .label_refresh
            .as_ref()
            .is_some_and(|(w, _)| w.revision == lease.revision && w.lease_id == lease.lease_id)
        {
            return Ok(());
        }
        if let Some(after) = after {
            let (w, claimed) = state.label_refresh.as_mut().unwrap();
            w.after = after;
            *claimed = false;
        } else {
            state.label_refresh = None;
        }
        Ok(())
    }
}

#[tokio::test]
async fn label_refresh_recovery_and_reindex_keep_the_originating_trace() {
    use opentelemetry::trace::TracerProvider as _;
    use opentelemetry_sdk::trace::{InMemorySpanExporter, SdkTracerProvider};
    use tracing::{Instrument as _, instrument::WithSubscriber as _};
    use tracing_subscriber::layer::SubscriberExt as _;
    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let exporter = InMemorySpanExporter::default();
    let provider = SdkTracerProvider::builder()
        .with_simple_exporter(exporter.clone())
        .build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("label-test")));
    async {
        tracing::callsite::rebuild_interest_cache();
        let (service, fake) = rename_service();
        let catalog = fake.0.lock().unwrap().import.provider_catalog.clone();
        fake.0.lock().unwrap().import.provider_catalog = Err(EmailApiError::Transient {
            message: "unavailable".into(),
        });
        assert!(
            !service
                .rename(
                    &super::fakes::link().macro_id,
                    LINK,
                    Uuid::from_u128(99),
                    "After"
                )
                .instrument(tracing::info_span!("label.request"))
                .await
                .unwrap()
        );
        assert!(
            fake.0
                .lock()
                .unwrap()
                .label_refresh
                .as_ref()
                .unwrap()
                .0
                .traceparent
                .is_some()
        );
        fake.0.lock().unwrap().import.provider_catalog = catalog;
        assert!(service.execute_once().await.unwrap());
        assert!(service.execute_once().await.unwrap());
    }
    .with_subscriber(subscriber)
    .await;
    let spans = exporter.get_finished_spans().unwrap();
    let request = spans
        .iter()
        .find(|span| span.name == "label.request")
        .unwrap();
    let turns: Vec<_> = spans
        .iter()
        .filter(|span| span.name == "email.label.refresh")
        .collect();
    assert_eq!(turns.len(), 2);
    for turn in turns {
        assert_eq!(
            turn.span_context.trace_id(),
            request.span_context.trace_id()
        );
        assert_ne!(turn.parent_span_id, opentelemetry::trace::SpanId::INVALID);
    }
}
