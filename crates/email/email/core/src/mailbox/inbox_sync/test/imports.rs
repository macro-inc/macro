use super::{
    fakes::{Call, LINK, MESSAGE, THREAD, input, make_service},
    import_fakes::received_message,
    *,
};
use email_api_client_core::models::{EmailApiError, MessageWithCalendarParts, RateLimitOrigin};
fn operation() -> InboxSyncOperation {
    InboxSyncOperation::UpsertMessage(UpsertMessagePayload {
        provider_message_id: "message-1".into(),
    })
}
fn names(calls: &[Call]) -> Vec<&'static str> {
    calls
        .iter()
        .filter_map(|c| {
            if let Call::Import(n, _) = c {
                Some(*n)
            } else {
                None
            }
        })
        .collect()
}
fn setup() -> (
    InboxSyncService<fakes::Fake, fakes::Fake, fakes::Fake, fakes::Fake, fakes::Fake>,
    fakes::Fake,
) {
    let (svc, fake) = make_service(false);
    fake.0.lock().unwrap().import.fetched = Ok(Some(MessageWithCalendarParts {
        message: received_message(LINK, THREAD),
        calendar_parts: vec![],
    }));
    (svc, fake)
}
#[tokio::test]
async fn existing_message_read_failure_is_terminal_and_provider_absence_has_no_effects() {
    let (svc, fake) = setup();
    fake.0.lock().unwrap().failures.push(("message", 1));
    let (delete, error) = failure(svc.process(Ok(input(operation()))).await);
    assert!(delete);
    assert!(format!("{:#}", error.source).contains("before provider upsert"));
    let (svc, fake) = make_service(false);
    assert!(matches!(
        svc.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert_eq!(names(&fake.calls()), vec!["get_message"]);
}
#[tokio::test]
async fn resync_reads_stored_labels_then_both_pending_snapshots_around_the_fetch() {
    let (svc, fake) = setup();
    {
        let mut s = fake.0.lock().unwrap();
        s.pending.push_back(vec!["INBOX".into()]);
        s.import.labels_during_fetch = Some(vec!["STARRED".into()]);
    }
    assert!(matches!(
        svc.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = fake.calls();
    let at = calls
        .iter()
        .position(|c| matches!(c, Call::Import("get_message", _)))
        .unwrap();
    assert!(matches!(calls[at - 2], Call::Labels));
    assert!(matches!(calls[at - 1], Call::Pending));
    assert!(matches!(calls[at + 1], Call::Pending));
    let snap = calls
        .iter()
        .find_map(|c| {
            if let Call::Import("insert_message", v) = c {
                Some(v)
            } else {
                None
            }
        })
        .unwrap();
    assert!(snap.to_string().contains("STARRED"));
    assert!(snap.to_string().contains("INBOX"));
}
#[tokio::test]
async fn a_resync_after_read_failure_masks_provider_failure_before_routing() {
    let (svc, fake) = setup();
    {
        let mut s = fake.0.lock().unwrap();
        s.import.fetched = Err(EmailApiError::Forbidden);
        s.failures.push(("pending", 2));
    }
    let (delete, error) = failure(svc.process(Ok(input(operation()))).await);
    assert!(!delete);
    assert_eq!(error.reason, FailureReason::DatabaseQueryFailed);
    assert!(
        !fake
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Enqueue(_, _)))
    );
}
#[tokio::test]
async fn insertion_paths_keep_prepare_insert_lookup_invitation_order() {
    for whole_thread in [false, true] {
        let (svc, fake) = setup();
        {
            let mut s = fake.0.lock().unwrap();
            s.import.thread_exists = !whole_thread;
            s.import.thread_messages = Ok(vec![MessageWithCalendarParts {
                message: received_message(LINK, THREAD),
                calendar_parts: vec![],
            }]);
        }
        assert!(matches!(
            svc.process(Ok(input(operation()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        let n = names(&fake.calls());
        let first = if whole_thread {
            "prepare_threads"
        } else {
            "prepare_message"
        };
        let insert = if whole_thread {
            "insert_thread"
        } else {
            "insert_message"
        };
        assert!(n.iter().position(|n| *n == first) < n.iter().position(|n| *n == insert));
        assert!(n.iter().position(|n| *n == insert) < n.iter().position(|n| *n == "message_ids"));
        assert!(
            n.iter().position(|n| *n == "message_ids") < n.iter().position(|n| *n == "invitations")
        );
    }
}
#[tokio::test]
async fn upsert_query_and_insert_failures_keep_their_original_classification() {
    for (step, terminal, whole_thread) in [
        ("thread_ids", false, false),
        ("insert_message", false, false),
        ("insert_thread", false, true),
        ("message_ids", true, false),
    ] {
        let (svc, fake) = setup();
        {
            let mut s = fake.0.lock().unwrap();
            s.import.thread_exists = !whole_thread;
            s.failures.push((step, 1));
        }
        let (delete, error) = failure(svc.process(Ok(input(operation()))).await);
        assert_eq!(delete, terminal);
        assert_eq!(error.reason, FailureReason::DatabaseQueryFailed);
        assert_eq!(names(&fake.calls()).last(), Some(&step));
    }
}
#[tokio::test]
async fn provider_refusals_use_the_same_retry_policy_for_message_and_thread_reads() {
    for retry in [false, true] {
        for thread in [false, true] {
            let (mut svc, fake) = setup();
            svc.retry_worker = retry;
            {
                let mut s = fake.0.lock().unwrap();
                let err = EmailApiError::RateLimited {
                    retry_after: None,
                    origin: RateLimitOrigin::Local,
                };
                if thread {
                    s.import.thread_exists = false;
                    s.import.thread_messages = Err(err);
                } else {
                    s.import.fetched = Err(err);
                }
            }
            let (delete, error) = failure(svc.process(Ok(input(operation()))).await);
            assert_eq!(delete, !retry);
            assert_eq!(error.reason, FailureReason::GmailApiRateLimited);
            assert_eq!(
                fake.calls()
                    .iter()
                    .filter(|c| matches!(c, Call::Enqueue(true, _)))
                    .count(),
                usize::from(!retry)
            );
        }
    }
}
#[tokio::test]
async fn drafts_skip_invitation_saving_and_mutable_drafts_always_publish() {
    for previous in [false, true] {
        let (svc, fake) = setup();
        {
            let mut s = fake.0.lock().unwrap();
            if !previous {
                s.message = None;
            }
            s.import
                .fetched
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .message
                .is_draft = true;
        }
        assert!(matches!(
            svc.process(Ok(input(operation()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        assert!(!names(&fake.calls()).contains(&"invitations"));
        assert!(
            fake.calls().iter().any(
                |c| matches!(c,Call::Event(v)if v["event_type"]=="email.message_draft_synced")
            )
        );
    }
}
#[tokio::test]
async fn immutable_redelivery_does_not_publish_or_notify_again() {
    let (mut svc, fake) = setup();
    svc.features.notifications_enabled = true;
    fake.0.lock().unwrap().message = None;
    assert!(matches!(
        svc.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    fake.0.lock().unwrap().calls.clear();
    assert!(matches!(
        svc.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert!(
        !fake
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Event(_) | Call::Import("notify", _)))
    );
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

/// Gmail often reports a label added after a message arrived as another
/// upsert of that message. Search finds the message by its new label only if
/// the thread is reindexed.
#[tokio::test]
async fn a_resync_that_changes_labels_reindexes_the_thread() {
    let labels = |ids: &[&str]| {
        ids.iter()
            .map(|id| super::fakes::label(id))
            .collect::<Vec<_>>()
    };
    for (case, before, after) in [
        ("added", vec!["INBOX"], vec!["INBOX", "Label_1"]),
        ("removed", vec!["INBOX", "Label_1"], vec!["INBOX"]),
        ("swapped", vec!["INBOX"], vec!["SENT"]),
        ("cleared", vec!["INBOX"], vec![]),
    ] {
        let (svc, fake) = setup();
        {
            let mut s = fake.0.lock().unwrap();
            s.labels = labels(&before);
            s.import.labels_after_insert = Some(labels(&after));
        }
        assert!(matches!(
            svc.process(Ok(input(operation()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        let calls = fake.calls();
        let published = events(&calls);
        assert_eq!(published.len(), 1, "{case}");
        assert_eq!(
            published[0]["event_type"], "email.threads_reindex_requested",
            "{case}"
        );
        assert_eq!(
            published[0]["metadata"],
            serde_json::json!({
                "link_id": LINK,
                "owner": "macro|owner@example.com",
                "thread_ids": [THREAD],
                "reason": "provider_changed",
            }),
            "{case}"
        );
        let insert = calls
            .iter()
            .position(|c| matches!(c, Call::Import("insert_message", _)))
            .unwrap();
        let publish = calls
            .iter()
            .position(|c| matches!(c, Call::Event(_)))
            .unwrap();
        assert!(insert < publish, "{case}");
    }
}

/// A re-sync of an unchanged message, or of one whose labels come back in
/// another order, asks for nothing.
#[tokio::test]
async fn a_resync_that_leaves_the_labels_alone_publishes_nothing() {
    let (svc, fake) = setup();
    {
        let mut s = fake.0.lock().unwrap();
        s.labels = vec![super::fakes::label("INBOX"), super::fakes::label("Label_1")];
        s.import.labels_after_insert = Some(vec![
            super::fakes::label("Label_1"),
            super::fakes::label("INBOX"),
        ]);
    }
    assert!(matches!(
        svc.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert!(events(&fake.calls()).is_empty());
}

/// A retry would find the new labels already stored, so a failed read of them
/// asks for the reindex rather than dropping it.
#[tokio::test]
async fn a_resync_whose_labels_cannot_be_read_back_reindexes_the_thread() {
    let (svc, fake) = setup();
    fake.0.lock().unwrap().failures.push(("labels", 2));
    assert!(matches!(
        svc.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = fake.calls();
    let published = events(&calls);
    assert_eq!(published.len(), 1);
    assert_eq!(
        published[0]["event_type"],
        "email.threads_reindex_requested"
    );
}

/// A message's own event already indexes it with its current labels.
#[tokio::test]
async fn a_resync_with_its_own_event_publishes_only_that() {
    let (svc, fake) = setup();
    {
        let mut s = fake.0.lock().unwrap();
        s.message.as_mut().unwrap().is_draft = true;
        let mut message = received_message(LINK, THREAD);
        message.is_draft = true;
        s.import.fetched = Ok(Some(MessageWithCalendarParts {
            message,
            calendar_parts: vec![],
        }));
        s.import.labels_after_insert = Some(vec![super::fakes::label("Label_1")]);
    }
    assert!(matches!(
        svc.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = fake.calls();
    let published = events(&calls);
    assert_eq!(published.len(), 1);
    assert_eq!(published[0]["event_type"], "email.message_draft_synced");
}

#[tokio::test]
async fn attachment_gates_skip_claims_and_query_failures_stop_publication() {
    let (mut svc, fake) = setup();
    svc.features.attachment_upload = true;
    assert!(matches!(
        svc.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert!(!names(&fake.calls()).contains(&"documents"));
}
#[tokio::test]
async fn signal_notifications_push_to_every_recipient() {
    let (mut svc, fake) = setup();
    svc.features.notifications_enabled = true;
    {
        let mut s = fake.0.lock().unwrap();
        s.message = None;
        s.import.previews.push_back(true);
        s.import.primaries = vec![
            "macro|staff@macro.com".into(),
            "macro|delegate@example.com".into(),
            "invalid".into(),
        ];
    }
    assert!(matches!(
        svc.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = fake.calls();
    let n: Vec<_> = calls
        .iter()
        .filter_map(|c| {
            if let Call::Import("notify", v) = c {
                Some(v)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(n.len(), 1);
    assert_eq!(n[0][0].as_array().unwrap().len(), 3);
    assert_eq!(n[0][1], true);
    assert_eq!(n[0][2], true);
}

fn parsed_attachment() -> email_types::service::attachment::Attachment {
    email_types::service::attachment::Attachment {
        db_id: Uuid::from_u128(80),
        provider_id: None,
        data_url: None,
        reference_url: None,
        filename: Some("file.pdf".into()),
        mime_type: Some("application/pdf".into()),
        size_bytes: None,
        sfs_id: None,
        content_id: None,
    }
}
fn claimed(id: u128, mime: &str) -> email_types::service::attachment::AttachmentUploadMetadata {
    email_types::service::attachment::AttachmentUploadMetadata {
        attachment_db_id: Uuid::from_u128(id),
        email_provider_id: "message-1".into(),
        provider_attachment_id: format!("att-{id}"),
        mime_type: mime.into(),
        filename: Some("file.pdf".into()),
        internal_date_ts: Default::default(),
        message_db_id: MESSAGE,
        thread_db_id: THREAD,
        sender_email: None,
        subject: None,
    }
}
fn with_attachments() -> (
    InboxSyncService<fakes::Fake, fakes::Fake, fakes::Fake, fakes::Fake, fakes::Fake>,
    fakes::Fake,
) {
    let (mut svc, fake) = setup();
    svc.features.attachment_upload = true;
    {
        let mut s = fake.0.lock().unwrap();
        s.import
            .fetched
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .message
            .attachments
            .push(parsed_attachment());
        s.import.documents = vec![claimed(80, "application/pdf")];
        s.import.media = vec![claimed(81, "image/png"), claimed(82, "image/gif")];
    }
    (svc, fake)
}
#[tokio::test]
async fn a_failed_claim_uploads_the_successful_sibling_before_redelivery() {
    for (failed, uploads) in [("documents", 2), ("media", 1)] {
        let (svc, fake) = with_attachments();
        fake.0.lock().unwrap().failures.push((failed, 1));
        let (delete, error) = failure(svc.process(Ok(input(operation()))).await);
        assert!(!delete);
        assert_eq!(error.reason, FailureReason::DatabaseQueryFailed);
        assert_eq!(
            names(&fake.calls())
                .iter()
                .filter(|n| **n == "upload")
                .count(),
            uploads
        );
    }
}

#[tokio::test]
async fn terminal_contact_failure_preserves_sibling_uploads_and_claim_redelivery() {
    for document_failed in [false, true] {
        let (mut svc, fake) = with_attachments();
        svc.features.contacts_sync = true;
        {
            let mut state = fake.0.lock().unwrap();
            state
                .import
                .fetched
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .message
                .from = Some(email_types::service::address::ContactInfo {
                email: "peer@example.net".into(),
                name: None,
                photo_url: None,
            });
            state.failures.push(("connect", 1));
            if document_failed {
                state.failures.push(("documents", 1));
            }
        }
        let (delete, error) = failure(svc.process(Ok(input(operation()))).await);
        assert_eq!(delete, !document_failed);
        let reason = if document_failed {
            FailureReason::DatabaseQueryFailed
        } else {
            FailureReason::SqsEnqueueFailed
        };
        assert_eq!(error.reason, reason);
        assert_eq!(
            names(&fake.calls())
                .iter()
                .filter(|n| **n == "upload")
                .count(),
            if document_failed { 2 } else { 3 }
        );
    }
}

#[tokio::test]
async fn failed_recipient_lookup_releases_claims_and_preserves_a_sibling_retry() {
    for document_failed in [false, true] {
        let (svc, fake) = with_attachments();
        {
            let mut state = fake.0.lock().unwrap();
            state.failures.push(("attachment_recipients", 1));
            if document_failed {
                state.failures.push(("documents", 1));
            }
        }
        let (delete, error) = failure(svc.process(Ok(input(operation()))).await);
        assert_eq!(delete, !document_failed);
        assert_eq!(error.reason, FailureReason::DatabaseQueryFailed);
        let calls = fake.calls();
        assert!(!names(&calls).contains(&"upload"));
        assert_eq!(
            names(&calls).iter().filter(|n| **n == "release").count(),
            if document_failed { 2 } else { 3 }
        );
    }
}
#[tokio::test]
async fn a_refused_upload_releases_itself_and_the_untried_suffix_before_retry_routing() {
    let (svc, fake) = with_attachments();
    {
        let mut s = fake.0.lock().unwrap();
        s.import.upload_results.extend([
            Ok("one".into()),
            Err(InboxSyncUploadError::RateLimited(
                EmailApiError::RateLimited {
                    retry_after: None,
                    origin: RateLimitOrigin::Local,
                },
            )),
        ]);
    }
    let (delete, error) = failure(svc.process(Ok(input(operation()))).await);
    assert!(delete);
    assert_eq!(error.reason, FailureReason::GmailApiRateLimited);
    let calls = fake.calls();
    let releases: Vec<_> = calls
        .iter()
        .filter_map(|c| {
            if let Call::Import("release", v) = c {
                Some(v.as_str().unwrap())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        releases,
        vec![
            "00000000-0000-0000-0000-000000000051",
            "00000000-0000-0000-0000-000000000052"
        ]
    );
    assert_eq!(names(&calls).iter().filter(|n| **n == "upload").count(), 2);
    let refresh = calls
        .iter()
        .position(|c| matches!(c, Call::Import("refresh", _)))
        .unwrap();
    let queued = calls
        .iter()
        .position(|c| matches!(c, Call::Enqueue(true, _)))
        .unwrap();
    assert!(refresh < queued);
}
#[tokio::test]
async fn release_failure_prevents_retry_queue_publication() {
    let (svc, fake) = with_attachments();
    {
        let mut s = fake.0.lock().unwrap();
        s.import
            .upload_results
            .push_back(Err(InboxSyncUploadError::RateLimited(
                EmailApiError::RateLimited {
                    retry_after: None,
                    origin: RateLimitOrigin::Local,
                },
            )));
        s.failures.push(("release", 1));
    }
    let (delete, error) = failure(svc.process(Ok(input(operation()))).await);
    assert!(!delete);
    assert_eq!(error.reason, FailureReason::DatabaseQueryFailed);
    assert!(
        !fake
            .calls()
            .iter()
            .any(|c| matches!(c, Call::Enqueue(_, _)))
    );
}
#[tokio::test]
async fn deleted_and_other_upload_failures_continue_with_the_remaining_attachments() {
    let (svc, fake) = with_attachments();
    fake.0.lock().unwrap().import.upload_results.extend([
        Err(InboxSyncUploadError::AttachmentDeleted),
        Err(InboxSyncUploadError::Other(Box::new(
            std::io::Error::other("failed"),
        ))),
        Ok("last".into()),
    ]);
    assert!(matches!(
        svc.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let n = names(&fake.calls());
    assert_eq!(n.iter().filter(|n| **n == "upload").count(), 3);
    assert!(!n.contains(&"release"));
}
#[tokio::test]
async fn crm_fanout_normalizes_deduplicates_and_omits_self_and_invalid_addresses() {
    let (svc, fake) = setup();
    {
        let mut s = fake.0.lock().unwrap();
        let msg = &mut s.import.fetched.as_mut().unwrap().as_mut().unwrap().message;
        msg.is_sent = true;
        msg.to = [
            " Friend@Example.com ",
            "friend@example.com",
            "Owner@example.com",
            "bad",
            "x@@example.com",
        ]
        .into_iter()
        .map(|email| email_types::service::address::ContactInfo {
            email: email.into(),
            name: Some("friend".into()),
            photo_url: None,
        })
        .collect();
    }
    assert!(matches!(
        svc.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let sends: Vec<_> = fake
        .calls()
        .into_iter()
        .filter_map(|c| {
            if let Call::Import("crm_population", v) = c {
                Some(v)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(sends.len(), 1);
    let contacts = sends[0]["contacts"].as_array().unwrap();
    assert_eq!(contacts.len(), 1);
    assert_eq!(contacts[0]["contact_email"], "friend@example.com");
    assert_eq!(contacts[0]["contact_name"], "friend");
}
#[tokio::test]
async fn crm_fanout_rejects_each_malformed_shape_and_preserves_valid_neighbours() {
    use email_types::service::backfill::PopulateCrmContactPayload;

    for malformed in ["@example.com", "local@", "local@extra@example.com"] {
        let (svc, fake) = setup();
        let at = chrono::DateTime::from_timestamp(123, 0).unwrap();
        {
            let mut state = fake.0.lock().unwrap();
            let message = &mut state
                .import
                .fetched
                .as_mut()
                .unwrap()
                .as_mut()
                .unwrap()
                .message;
            message.is_sent = true;
            message.internal_date_ts = Some(at);
            message.to = [
                (" First@Example.com ", "First"),
                (malformed, "Invalid"),
                ("Second@Example.com", "Second"),
                (" Owner@Example.com ", "Self"),
                ("first@example.com", "Duplicate first"),
                ("third@example.com", "Third"),
                (" second@example.com ", "Duplicate second"),
            ]
            .into_iter()
            .map(|(email, name)| email_types::service::address::ContactInfo {
                email: email.into(),
                name: Some(name.into()),
                photo_url: None,
            })
            .collect();
        }

        assert!(matches!(
            svc.process(Ok(input(operation()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        let sent: Vec<PopulateCrmContactPayload> = fake
            .calls()
            .into_iter()
            .filter_map(|call| match call {
                Call::Import("crm_population", value) => {
                    assert_eq!(value["linkId"], serde_json::json!(LINK));
                    Some(serde_json::from_value::<Vec<_>>(value["contacts"].clone()).unwrap())
                }
                _ => None,
            })
            .flatten()
            .collect();
        let expected = [
            ("first@example.com", "First"),
            ("second@example.com", "Second"),
            ("third@example.com", "Third"),
        ]
        .map(|(email, name)| PopulateCrmContactPayload {
            live_mail: true,
            contact_email: email.into(),
            contact_name: Some(name.into()),
            first_at: at,
            last_at: at,
            is_sent: true,
        });
        assert_eq!(sent, expected, "malformed address: {malformed}");
    }
}

#[tokio::test]
async fn a_failed_crm_fanout_remains_retryable_after_the_message_was_committed() {
    let (svc, fake) = with_attachments();
    {
        let mut s = fake.0.lock().unwrap();
        s.import
            .fetched
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .message
            .from = Some(email_types::service::address::ContactInfo {
            email: "friend@example.com".into(),
            name: None,
            photo_url: None,
        });
        // A terminal attachment preparation failure must not consume the CRM retry.
        s.failures.push(("attachment_recipients", 1));
        s.failures.push(("crm_population", 1));
    }
    let (delete, error) = failure(svc.process(Ok(input(operation()))).await);
    assert!(!delete);
    assert_eq!(error.reason, FailureReason::SqsEnqueueFailed);
    let n = names(&fake.calls());
    assert!(n.contains(&"insert_message"));
    assert!(!n.contains(&"refresh"));
}
#[tokio::test]
async fn contact_connections_follow_direction_and_enqueue_failure_is_terminal() {
    let (mut svc, fake) = setup();
    svc.features.contacts_sync = true;
    {
        let mut s = fake.0.lock().unwrap();
        s.import
            .fetched
            .as_mut()
            .unwrap()
            .as_mut()
            .unwrap()
            .message
            .from = Some(email_types::service::address::ContactInfo {
            email: "friend@example.com".into(),
            name: None,
            photo_url: None,
        });
        s.failures.push(("connect", 1));
    }
    let (delete, error) = failure(svc.process(Ok(input(operation()))).await);
    assert!(delete);
    assert_eq!(error.reason, FailureReason::SqsEnqueueFailed);
    assert!(format!("{:#}", error.source).contains("Failed to enqueue contacts message"));
}
#[tokio::test]
async fn sent_mail_connects_tagged_recipients_as_written_and_spam_connects_nobody() {
    for spam in [false, true] {
        let (mut svc, fake) = setup();
        svc.features.contacts_sync = true;
        {
            let mut s = fake.0.lock().unwrap();
            let message = &mut s.import.fetched.as_mut().unwrap().as_mut().unwrap().message;
            message.is_sent = true;
            if spam {
                message.labels = vec![
                    super::fakes::label(email_types::service::label::system_labels::SPAM).into(),
                ];
            }
            message.to = [" Pal+News@Example.com ", "pal@example.com"]
                .into_iter()
                .map(|email| email_types::service::address::ContactInfo {
                    email: email.into(),
                    name: None,
                    photo_url: None,
                })
                .collect();
            message.cc = vec![email_types::service::address::ContactInfo {
                email: "pal+news@example.com".into(),
                name: None,
                photo_url: None,
            }];
        }

        assert!(matches!(
            svc.process(Ok(input(operation()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        let connected: Vec<_> = fake
            .calls()
            .into_iter()
            .filter_map(|call| match call {
                Call::Import("connect", value) => Some(value),
                _ => None,
            })
            .collect();
        if spam {
            assert!(connected.is_empty());
        } else {
            assert_eq!(
                connected,
                [serde_json::json!([
                    "macro|pal+news@example.com",
                    "macro|pal@example.com"
                ])]
            );
        }
    }
}
#[tokio::test]
async fn notification_query_failures_retry_after_the_insert_and_publication_failure_is_best_effort()
{
    for step in [
        "message",
        "sender_contacts",
        "previews",
        "primaries",
        "notify",
    ] {
        let (mut svc, fake) = setup();
        svc.features.notifications_enabled = true;
        {
            let mut s = fake.0.lock().unwrap();
            s.message = None;
            s.import.previews.push_back(true);
            s.failures
                .push((step, if step == "message" { 2 } else { 1 }));
        }
        let outcome = svc.process(Ok(input(operation()))).await;
        if step == "notify" {
            assert!(matches!(outcome, InboxSyncDisposition::DoneDelete));
        } else {
            let (delete, error) = failure(outcome);
            assert!(!delete);
            assert_eq!(error.reason, FailureReason::DatabaseQueryFailed);
        }
        assert!(names(&fake.calls()).contains(&"insert_message"));
    }
}

#[tokio::test]
async fn staff_inbox_notifications_skip_realtime_and_push() {
    let (mut svc, fake) = setup();
    svc.features.notifications_enabled = true;
    {
        let mut s = fake.0.lock().unwrap();
        s.link.as_mut().unwrap().macro_id =
            MacroUserIdStr::try_from("macro|staff@macro.com".to_owned()).unwrap();
        s.message = None;
        s.import.previews.extend([false, true]);
        s.import.primaries = vec!["macro|delegate@example.com".into()];
    }
    assert!(matches!(
        svc.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = fake.calls();
    let n: Vec<_> = calls
        .iter()
        .filter_map(|c| {
            if let Call::Import("notify", v) = c {
                Some(v)
            } else {
                None
            }
        })
        .collect();
    assert_eq!(n.len(), 1);
    assert_eq!(n[0][0].as_array().unwrap().len(), 2);
    assert_eq!(n[0][1], false);
    assert_eq!(n[0][2], false);
}
#[tokio::test]
async fn sent_draft_read_old_or_missing_committed_messages_never_query_notification_tiers() {
    for kind in 0..5 {
        let (mut svc, fake) = setup();
        svc.features.notifications_enabled = true;
        {
            let mut s = fake.0.lock().unwrap();
            s.message = None;
            s.import.previews.push_back(true);
            if kind == 0 {
                s.import.committed = None;
            } else {
                let message = s.import.committed.as_mut().unwrap();
                message.is_sent = kind == 1;
                message.is_draft = kind == 2;
                // Already read when it arrives: read in another app first, or
                // old mail imported or moved into the mailbox.
                message.is_read = kind == 3;
                // Unread, but dated long before it reached the mailbox: an import.
                if kind == 4 {
                    message.created_at = chrono::Utc::now();
                    message.internal_date_ts =
                        Some(message.created_at - chrono::Duration::days(200));
                }
            }
        }
        assert!(matches!(
            svc.process(Ok(input(operation()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        let n = names(&fake.calls());
        assert!(!n.contains(&"sender_contacts"));
        assert!(!n.contains(&"previews"));
        assert!(!n.contains(&"notify"));
    }
}

#[tokio::test]
async fn whole_thread_construction_keeps_message_order_flags_and_shared_thread_identity() {
    for empty in [false, true] {
        let (svc, fake) = setup();
        {
            let mut s = fake.0.lock().unwrap();
            s.import.thread_exists = false;
            let mut first = received_message(LINK, THREAD);
            first.provider_id = Some("early".into());
            first.internal_date_ts = Some(chrono::DateTime::from_timestamp(10, 0).unwrap());
            first.is_sent = true;
            first.is_read = true;
            first.labels.clear();
            let mut second = received_message(LINK, THREAD);
            second.provider_id = Some("late".into());
            second.internal_date_ts = Some(chrono::DateTime::from_timestamp(20, 0).unwrap());
            second.is_read = false;
            second.labels = vec![super::fakes::label("INBOX").into()];
            s.import.thread_messages = Ok(if empty {
                vec![]
            } else {
                vec![
                    MessageWithCalendarParts {
                        message: second,
                        calendar_parts: vec![],
                    },
                    MessageWithCalendarParts {
                        message: first,
                        calendar_parts: vec![],
                    },
                ]
            });
            if empty {
                s.failures.push(("message_ids", 1));
            }
        }
        let _ = svc.process(Ok(input(operation()))).await;
        let calls = fake.calls();
        let thread = calls
            .iter()
            .find_map(|c| {
                if let Call::Import("insert_thread", v) = c {
                    Some(v)
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(thread["inbox_visible"], !empty);
        assert_eq!(thread["is_read"], empty);
        if empty {
            assert!(thread["messages"].as_array().unwrap().is_empty());
            assert!(thread["latest_inbound_message_ts"].is_null());
        } else {
            assert_eq!(thread["messages"][0]["provider_id"], "early");
            assert_eq!(thread["messages"][1]["provider_id"], "late");
            assert_eq!(thread["messages"][0]["thread_db_id"], thread["db_id"]);
            assert_eq!(thread["messages"][1]["thread_db_id"], thread["db_id"]);
        }
    }
}

#[tokio::test]
async fn an_arriving_message_reports_the_labels_it_brought_unless_spam_or_draft() {
    use super::fakes::label;
    let gained = Uuid::from_u128(0x99);
    for (case, whole_thread, spam, reported) in [
        ("into a stored thread", false, false, true),
        ("into a new thread", true, false, true),
        ("as spam", false, true, false),
    ] {
        let (svc, fake) = setup();
        {
            let mut s = fake.0.lock().unwrap();
            let mut message = received_message(LINK, THREAD);
            if spam {
                message.labels = vec![label("SPAM").into()];
            }
            s.message = None;
            s.gained_labels = vec![gained];
            s.import.thread_exists = !whole_thread;
            s.import.fetched = Ok(Some(MessageWithCalendarParts {
                message: message.clone(),
                calendar_parts: vec![],
            }));
            s.import.thread_messages = Ok(vec![MessageWithCalendarParts {
                message,
                calendar_parts: vec![],
            }]);
        }
        svc.process(Ok(input(operation()))).await;
        let calls = fake.calls();
        let received: Vec<_> = events(&calls)
            .into_iter()
            .filter(|event| event["event_type"] == "email.message_received")
            .collect();
        assert_eq!(received.len(), 1, "{case}");
        let labels = received[0]["metadata"].get("labels_gained").cloned();
        if reported {
            assert_eq!(labels, Some(serde_json::json!([gained])), "{case}");
        } else {
            assert_eq!(labels, None, "{case}");
        }
    }
}

#[tokio::test]
async fn a_resync_that_gives_its_thread_a_label_reports_it_instead_of_a_reindex() {
    let gained = Uuid::from_u128(0x99);
    let (svc, fake) = setup();
    {
        let mut s = fake.0.lock().unwrap();
        s.labels = vec![super::fakes::label("INBOX")];
        s.import.labels_after_insert = Some(vec![
            super::fakes::label("INBOX"),
            super::fakes::label("Label_1"),
        ]);
        s.gained_labels = vec![gained];
    }
    svc.process(Ok(input(operation()))).await;
    let calls = fake.calls();
    let published = events(&calls);
    assert_eq!(published.len(), 1);
    assert_eq!(published[0]["event_type"], "email.thread_labels_updated");
    assert_eq!(
        published[0]["metadata"]["labels_gained"],
        serde_json::json!([gained])
    );
    assert_eq!(published[0]["metadata"]["origin"], "provider_sync");
}

fn carrying(
    labels: &[&str],
    stored_catalog: &[&str],
    thread_exists: bool,
) -> (
    InboxSyncService<fakes::Fake, fakes::Fake, fakes::Fake, fakes::Fake, fakes::Fake>,
    fakes::Fake,
) {
    let (svc, fake) = setup();
    {
        let mut s = fake.0.lock().unwrap();
        let mut message = received_message(LINK, THREAD);
        message.labels = labels
            .iter()
            .map(|id| super::fakes::label(id).into())
            .collect();
        s.import.thread_exists = thread_exists;
        s.import.fetched = Ok(Some(MessageWithCalendarParts {
            message: message.clone(),
            calendar_parts: vec![],
        }));
        s.import.thread_messages = Ok(vec![MessageWithCalendarParts {
            message,
            calendar_parts: vec![],
        }]);
        s.import.catalog = stored_catalog
            .iter()
            .map(|id| super::fakes::label(id).into())
            .collect();
        s.import.provider_catalog = Ok(vec![super::fakes::label("Label_new").into()]);
    }
    (svc, fake)
}

// When this fails, a message carrying a label made in Gmail since the last
// catalog refresh is stored without that label.
#[tokio::test]
async fn a_message_with_a_label_the_stored_catalog_lacks_reads_gmails_catalog_before_it_is_stored()
{
    for thread_exists in [true, false] {
        let (svc, fake) = carrying(&["INBOX", "Label_new"], &["INBOX"], thread_exists);
        assert!(matches!(
            svc.process(Ok(input(operation()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        let names = names(&fake.calls());
        let stored = if thread_exists {
            "insert_message"
        } else {
            "insert_thread"
        };
        let catalog = names.iter().position(|name| *name == "upsert_catalog");
        let insert = names.iter().position(|name| *name == stored);
        assert!(
            catalog.is_some() && catalog < insert,
            "thread_exists={thread_exists}: {names:?}"
        );
    }
}

#[tokio::test]
async fn a_message_with_known_or_system_labels_never_reads_gmails_catalog() {
    for (labels, stored) in [
        (&["INBOX", "Label_new"][..], &["INBOX", "Label_new"][..]),
        (&["INBOX", "UNREAD", "CATEGORY_PROMOTIONS"][..], &[][..]),
    ] {
        let (svc, fake) = carrying(labels, stored, true);
        assert!(matches!(
            svc.process(Ok(input(operation()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        assert!(!names(&fake.calls()).contains(&"provider_catalog"));
    }
}

#[tokio::test]
async fn sent_message_contacts_preserve_plus_subaddresses() {
    let address = |email: &str| email_types::service::address::ContactInfo {
        email: email.into(),
        name: None,
        photo_url: None,
    };
    let (mut svc, fake) = setup();
    svc.features.contacts_sync = true;
    {
        let mut s = fake.0.lock().unwrap();
        let msg = &mut s.import.fetched.as_mut().unwrap().as_mut().unwrap().message;
        msg.is_sent = true;
        msg.is_draft = false;
        msg.from = Some(address("Owner@example.com"));
        msg.to = vec![address("alice@example.com")];
        msg.cc = vec![address("  Alice+Ops@Example.com ")];
        msg.bcc = vec![
            address("alice+ops@example.com"),
            address("bob+tag@example.com"),
        ];
    }
    assert!(matches!(
        svc.process(Ok(input(operation()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let connected: Vec<_> = fake
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            Call::Import("connect", value) => Some(value),
            _ => None,
        })
        .collect();
    assert_eq!(
        connected,
        vec![serde_json::json!([
            "macro|alice@example.com",
            "macro|alice+ops@example.com",
            "macro|bob+tag@example.com",
        ])]
    );
}
