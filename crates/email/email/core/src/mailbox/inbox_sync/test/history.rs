use super::{
    fakes::{Call, LINK, input, make_service},
    import_fakes::job,
    *,
};
use email_api_client_core::models::{
    ChangeBatch, EmailApiError, InboxChanges, RateLimitOrigin, SyncCursor,
};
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

#[tokio::test]
async fn missing_history_and_query_failure_keep_the_original_dispositions() {
    for missing in [false, true] {
        let (svc, fake) = make_service(false);
        if missing {
            fake.0.lock().unwrap().import.history = None;
        } else {
            fake.0.lock().unwrap().failures.push(("history", 1));
        }
        let (delete, error) = failure(svc.process(Ok(input(gmail_notification()))).await);
        assert_eq!(delete, missing);
        assert_eq!(error.reason, FailureReason::DatabaseQueryFailed);
        assert!(format!("{:#}", error.source).starts_with("gmail_message: "));
        assert_eq!(names(&fake.calls()), vec!["history"]);
    }
}
#[tokio::test]
async fn equal_or_newer_history_skips_every_provider_and_journal_call() {
    for cursor in ["42", "100"] {
        let (svc, fake) = make_service(false);
        fake.0.lock().unwrap().import.history = Some(cursor.into());
        assert!(matches!(
            svc.process(Ok(input(gmail_notification()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        assert_eq!(names(&fake.calls()), vec!["history"]);
    }
}
#[tokio::test]
async fn incremental_history_reads_and_accepts_changes_on_the_stored_catalog() {
    let (svc, fake) = make_service(false);
    // Mail inside the window reads no catalog, label change reads on or off.
    svc.features.label_change_reads.set(true);
    fake.0.lock().unwrap().import.history = Some("1".into());
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert_eq!(
        names(&fake.calls()),
        vec!["history", "claim_catalog_refresh", "changes", "accept"]
    );
}
#[tokio::test]
async fn a_due_catalog_refresh_reconciles_the_catalog_before_reading_changes() {
    let (svc, fake) = make_service(false);
    {
        let mut s = fake.0.lock().unwrap();
        s.import.history = Some("1".into());
        s.import.catalog_refresh_due = true;
    }
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert_eq!(
        names(&fake.calls()),
        vec![
            "history",
            "claim_catalog_refresh",
            "provider_catalog",
            "catalog",
            "changes",
            "accept"
        ]
    );
}
// When this fails, a label created, renamed or deleted in Gmail within five
// minutes of Macro's last read of its labels waits for a later read.
#[tokio::test]
async fn a_push_with_no_message_change_reads_the_catalog_inside_the_window() {
    let (svc, fake) = make_service(false);
    svc.features.label_change_reads.set(true);
    {
        let mut s = fake.0.lock().unwrap();
        s.import.history = Some("1".into());
        s.import.changes = Ok(ChangeBatch::new(
            InboxChanges::default(),
            SyncCursor::gmail("101"),
        ));
        s.import.provider_catalog = Ok(vec![super::fakes::label("added").into()]);
    }
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert_eq!(
        names(&fake.calls()),
        vec![
            "history",
            "claim_catalog_refresh",
            "changes",
            "accept",
            "provider_catalog",
            "catalog",
            "upsert_catalog",
            "catalog_delegates",
            "refresh_catalog"
        ]
    );
}

// When this fails, a push Gmail's history hasn't caught up with yet reads
// Gmail's labels for nothing.
#[tokio::test]
async fn a_push_whose_history_has_not_moved_reads_no_catalog() {
    let (svc, fake) = make_service(false);
    svc.features.label_change_reads.set(true);
    {
        let mut s = fake.0.lock().unwrap();
        s.import.history = Some("1".into());
        s.import.changes = Ok(ChangeBatch::new(
            InboxChanges::default(),
            SyncCursor::gmail("1"),
        ));
    }
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert_eq!(
        names(&fake.calls()),
        vec!["history", "claim_catalog_refresh", "changes", "accept"]
    );
}

// When this fails, turning the label change reads off doesn't stop them, so
// the flag can't take back their Gmail reads.
#[tokio::test]
async fn a_push_with_no_message_change_reads_nothing_inside_the_window_while_label_change_reads_are_off()
 {
    let (svc, fake) = make_service(false);
    {
        let mut s = fake.0.lock().unwrap();
        s.import.history = Some("1".into());
        s.import.changes = Ok(ChangeBatch::new(
            InboxChanges::default(),
            SyncCursor::gmail("101"),
        ));
    }
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert_eq!(
        names(&fake.calls()),
        vec!["history", "claim_catalog_refresh", "changes", "accept"]
    );
}

#[tokio::test]
async fn a_push_with_no_message_change_reads_the_catalog_once_when_the_window_is_due() {
    let (svc, fake) = make_service(false);
    svc.features.label_change_reads.set(true);
    {
        let mut s = fake.0.lock().unwrap();
        s.import.history = Some("1".into());
        s.import.catalog_refresh_due = true;
        s.import.changes = Ok(ChangeBatch::new(
            InboxChanges::default(),
            SyncCursor::gmail("101"),
        ));
    }
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert_eq!(
        names(&fake.calls()),
        vec![
            "history",
            "claim_catalog_refresh",
            "provider_catalog",
            "catalog",
            "changes",
            "accept"
        ]
    );
}

#[tokio::test]
async fn a_catalog_read_for_a_push_with_no_message_change_that_fails_still_accepts_it() {
    for failure in ["provider", "read"] {
        let (svc, fake) = make_service(false);
        svc.features.label_change_reads.set(true);
        {
            let mut s = fake.0.lock().unwrap();
            s.import.history = Some("1".into());
            s.import.changes = Ok(ChangeBatch::new(
                InboxChanges::default(),
                SyncCursor::gmail("101"),
            ));
            match failure {
                "provider" => {
                    s.import.provider_catalog = Err(EmailApiError::RateLimited {
                        retry_after: None,
                        origin: RateLimitOrigin::Local,
                    })
                }
                _ => s.failures.push(("catalog", 1)),
            }
        }
        assert!(
            matches!(
                svc.process(Ok(input(gmail_notification()))).await,
                InboxSyncDisposition::DoneDelete
            ),
            "{failure}"
        );
        let calls = fake.calls();
        assert!(names(&calls).contains(&"accept"), "{failure}");
        assert!(!names(&calls).contains(&"refresh_catalog"), "{failure}");
        assert!(
            !calls.iter().any(|c| matches!(c, Call::Enqueue(_, _))),
            "{failure}"
        );
    }
}

// A push no longer waits on Gmail's catalog: when the refresh can't run, the
// stored catalog serves it and nothing is requeued.
#[tokio::test]
async fn a_catalog_refresh_that_cannot_run_still_reads_and_accepts_changes() {
    for failure in [
        "claim",
        "provider",
        "read",
        "delete_catalog",
        "upsert_catalog",
    ] {
        let (svc, fake) = make_service(false);
        {
            let mut s = fake.0.lock().unwrap();
            s.import.history = Some("1".into());
            s.import.catalog_refresh_due = true;
            s.import.catalog = vec![super::fakes::label("gone").into()];
            s.import.provider_catalog = Ok(vec![super::fakes::label("added").into()]);
            match failure {
                "claim" => s.failures.push(("claim_catalog_refresh", 1)),
                "provider" => {
                    s.import.provider_catalog = Err(EmailApiError::RateLimited {
                        retry_after: None,
                        origin: RateLimitOrigin::Local,
                    })
                }
                "read" => s.failures.push(("catalog", 1)),
                step => s.failures.push((step, 1)),
            }
        }
        assert!(
            matches!(
                svc.process(Ok(input(gmail_notification()))).await,
                InboxSyncDisposition::DoneDelete
            ),
            "{failure}"
        );
        let calls = fake.calls();
        assert!(names(&calls).ends_with(&["changes", "accept"]), "{failure}");
        assert!(!names(&calls).contains(&"refresh_catalog"), "{failure}");
        assert!(
            !calls.iter().any(|c| matches!(c, Call::Enqueue(_, _))),
            "{failure}"
        );
    }
}
#[tokio::test]
async fn malformed_history_creates_or_reuses_a_recovery_job_then_repairs_the_cursor() {
    for reuse in [false, true] {
        let (svc, fake) = make_service(false);
        {
            let mut s = fake.0.lock().unwrap();
            s.import.history = Some("invalid".into());
            if reuse {
                s.import.jobs.push_back(Some(job()));
            }
        }
        let (delete, error) = failure(svc.process(Ok(input(gmail_notification()))).await);
        assert!(delete);
        assert_eq!(error.reason, FailureReason::OutdatedHistoryId);
        assert!(
            format!("{:#}", error.source).contains("Failed to parse current history_id as u64")
        );
        let expected = if reuse {
            vec!["history", "active_job", "backfill_queue", "repair"]
        } else {
            vec![
                "history",
                "active_job",
                "insert_job",
                "backfill_queue",
                "repair",
            ]
        };
        assert_eq!(names(&fake.calls()), expected);
        let body = fake
            .calls()
            .into_iter()
            .find_map(|c| {
                if let Call::Import("backfill_queue", v) = c {
                    Some(v)
                } else {
                    None
                }
            })
            .unwrap();
        assert!(body.to_string().contains(&LINK.to_string()));
    }
}
#[tokio::test]
async fn recovery_insert_conflict_reads_the_winner_and_missing_winner_is_retryable() {
    for missing in [false, true] {
        let (svc, fake) = make_service(false);
        {
            let mut s = fake.0.lock().unwrap();
            s.import.history = Some("bad".into());
            s.import.insert_job = None;
            s.import
                .jobs
                .extend([None, if missing { None } else { Some(job()) }]);
        }
        let (delete, error) = failure(svc.process(Ok(input(gmail_notification()))).await);
        assert_eq!(delete, !missing);
        if missing {
            assert_eq!(
                format!("{:#}", error.source),
                "gmail_message: Failed to schedule stale-cursor backfill: \
                 backfill insert conflicted but no active job was found"
            );
        }
        assert_eq!(
            names(&fake.calls())
                .iter()
                .filter(|n| **n == "active_job")
                .count(),
            2
        );
    }
}
#[tokio::test]
async fn recovery_enqueue_failure_only_fails_new_jobs_and_cleanup_failure_masks_it() {
    for reuse in [false, true] {
        for cleanup_failure in [false, true] {
            let (svc, fake) = make_service(false);
            {
                let mut s = fake.0.lock().unwrap();
                s.import.history = Some("bad".into());
                if reuse {
                    s.import.jobs.push_back(Some(job()));
                }
                s.failures.push(("backfill_queue", 1));
                if cleanup_failure {
                    s.failures.push(("fail_job", 1));
                }
            }
            let (delete, error) = failure(svc.process(Ok(input(gmail_notification()))).await);
            assert!(!delete);
            assert_eq!(
                error.reason,
                if !reuse && cleanup_failure {
                    FailureReason::DatabaseQueryFailed
                } else {
                    FailureReason::SqsEnqueueFailed
                }
            );
            let calls = names(&fake.calls());
            assert_eq!(calls.contains(&"fail_job"), !reuse);
            assert!(!calls.contains(&"repair"));
        }
    }
}
#[tokio::test]
async fn a_failed_cursor_repair_remains_best_effort_after_publication() {
    let (svc, fake) = make_service(false);
    {
        let mut s = fake.0.lock().unwrap();
        s.import.history = Some("bad".into());
        s.failures.push(("repair", 1));
    }
    let (delete, error) = failure(svc.process(Ok(input(gmail_notification()))).await);
    assert!(delete);
    assert_eq!(error.reason, FailureReason::OutdatedHistoryId);
}
#[tokio::test]
async fn change_provider_failures_keep_their_queue_policy() {
    for retry in [false, true] {
        {
            for error in [
                EmailApiError::Forbidden,
                EmailApiError::AuthRequired,
                EmailApiError::RateLimited {
                    retry_after: None,
                    origin: RateLimitOrigin::Local,
                },
            ] {
                let rate = matches!(error, EmailApiError::RateLimited { .. });
                let (svc, fake) = make_service(retry);
                {
                    let mut s = fake.0.lock().unwrap();
                    s.import.history = Some("1".into());
                    s.import.changes = Err(error);
                }
                let (delete, _) = failure(svc.process(Ok(input(gmail_notification()))).await);
                assert_eq!(
                    fake.calls()
                        .iter()
                        .any(|c| matches!(c, Call::Enqueue(true, _))),
                    rate && !retry
                );
                if rate {
                    assert_eq!(delete, !retry);
                }
            }
        }
    }
}
#[tokio::test]
async fn expired_provider_cursor_schedules_recovery_before_its_terminal_error() {
    let (svc, fake) = make_service(false);
    {
        let mut s = fake.0.lock().unwrap();
        s.import.history = Some("1".into());
        s.import.changes = Err(EmailApiError::OutdatedCursor);
    }
    let (delete, error) = failure(svc.process(Ok(input(gmail_notification()))).await);
    assert!(delete);
    assert_eq!(error.reason, FailureReason::OutdatedHistoryId);
    assert_eq!(
        names(&fake.calls()),
        vec![
            "history",
            "claim_catalog_refresh",
            "changes",
            "active_job",
            "insert_job",
            "backfill_queue",
            "repair"
        ]
    );
}
#[tokio::test]
async fn history_query_and_journal_failures_stop_later_steps() {
    for step in ["accept", "active_job", "insert_job"] {
        let (svc, fake) = make_service(false);
        {
            let mut s = fake.0.lock().unwrap();
            s.import.history = Some(
                if step == "active_job" || step == "insert_job" {
                    "bad"
                } else {
                    "1"
                }
                .into(),
            );
            s.failures.push((step, 1));
        }
        let (delete, error) = failure(svc.process(Ok(input(gmail_notification()))).await);
        assert!(!delete);
        assert_eq!(error.reason, FailureReason::DatabaseQueryFailed);
        assert_eq!(names(&fake.calls()).last(), Some(&step));
    }
}

#[tokio::test]
async fn a_history_commit_that_times_out_on_a_lock_is_left_for_redelivery() {
    let (svc, fake) = make_service(false);
    {
        let mut s = fake.0.lock().unwrap();
        s.import.history = Some("1".into());
        s.failures.push(("accept", 1));
    }
    let InboxSyncDisposition::LeaveForRedelivery { error, .. } =
        svc.process(Ok(input(gmail_notification()))).await
    else {
        panic!("a lock timeout must leave the notification for redelivery");
    };
    assert_eq!(error.reason, FailureReason::DatabaseQueryFailed);
    assert_eq!(names(&fake.calls()).last(), Some(&"accept"));
}

#[tokio::test]
async fn a_history_lock_timeout_keeps_its_sqlstate_in_the_failure_chain() {
    let (svc, fake) = make_service(false);
    {
        let mut s = fake.0.lock().unwrap();
        s.import.history = Some("1".into());
        s.failures.push(("accept", 1));
    }
    let InboxSyncDisposition::LeaveForRedelivery { error, .. } =
        svc.process(Ok(input(gmail_notification()))).await
    else {
        panic!("a lock timeout must leave the notification for redelivery");
    };
    assert_eq!(
        format!("{:#}", error.source),
        "gmail_message: Failed to atomically accept Gmail history and its work: \
         mailbox persistence is unavailable: sqlstate 55P03"
    );
    assert!(error.source.chain().any(|cause| {
        cause
            .downcast_ref::<crate::mailbox::MailboxError>()
            .is_some_and(crate::mailbox::MailboxError::is_lock_timeout)
    }));
}

#[tokio::test]
async fn catalog_diff_deletes_missing_then_upserts_changed_and_new_labels() {
    let (svc, fake) = make_service(false);
    {
        let mut s = fake.0.lock().unwrap();
        s.import.history = Some("1".into());
        s.import.catalog_refresh_due = true;
        let mut old: email_types::service::label::Label = super::fakes::label("keep").into();
        old.name = Some("old".into());
        let mut changed = old.clone();
        changed.name = Some("new".into());
        s.import.catalog = vec![old, super::fakes::label("gone").into()];
        s.import.provider_catalog = Ok(vec![changed, super::fakes::label("added").into()]);
    }
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = fake.calls();
    let delete = calls
        .iter()
        .position(|c| matches!(c, Call::Import("delete_catalog", _)))
        .unwrap();
    let upsert = calls
        .iter()
        .position(|c| matches!(c, Call::Import("upsert_catalog", _)))
        .unwrap();
    assert!(delete < upsert);
    let Call::Import(_, ref labels) = calls[upsert] else {
        unreachable!()
    };
    assert_eq!(labels.as_array().unwrap().len(), 2);
}

// When this fails, a label added, renamed or removed in Gmail shows in an open
// tab only after a reload.
#[tokio::test]
async fn a_refresh_that_changes_the_catalog_tells_the_owners_open_tabs() {
    let (svc, fake) = make_service(false);
    {
        let mut s = fake.0.lock().unwrap();
        s.import.history = Some("1".into());
        s.import.catalog_refresh_due = true;
        let old: email_types::service::label::Label = super::fakes::label("keep").into();
        let mut renamed = old.clone();
        renamed.name = Some("renamed".into());
        s.import.catalog = vec![old];
        s.import.provider_catalog = Ok(vec![renamed]);
    }
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert_eq!(
        names(&fake.calls()),
        vec![
            "history",
            "claim_catalog_refresh",
            "provider_catalog",
            "catalog",
            "labelled_messages",
            "upsert_catalog",
            "catalog_delegates",
            "refresh_catalog",
            "changes",
            "accept"
        ]
    );
}

fn renamed_in_gmail(fake: &super::fakes::Fake) {
    let mut s = fake.0.lock().unwrap();
    s.import.history = Some("1".into());
    s.import.catalog_refresh_due = true;
    let old: email_types::service::label::Label = super::fakes::label("keep").into();
    let mut renamed = old.clone();
    renamed.name = Some("renamed".into());
    s.import.catalog = vec![old];
    s.import.provider_catalog = Ok(vec![renamed]);
}

fn catalog_viewers(calls: &[Call]) -> Vec<String> {
    calls
        .iter()
        .filter_map(|call| match call {
            Call::Import("refresh_catalog", viewer) => Some(viewer.as_str().unwrap().to_owned()),
            _ => None,
        })
        .collect()
}

// When this fails, someone the owner delegated a Gmail inbox to sees a label
// added or renamed in Gmail only after a reload.
#[tokio::test]
async fn a_catalog_change_tells_each_delegate_once_as_well_as_the_owner() {
    let (svc, fake) = make_service(false);
    renamed_in_gmail(&fake);
    fake.0.lock().unwrap().import.catalog_delegates = vec![
        "macro|delegate@example.com".into(),
        "macro|owner@example.com".into(),
    ];
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    assert_eq!(
        catalog_viewers(&fake.calls()),
        vec!["macro|owner@example.com", "macro|delegate@example.com"]
    );
}

// When this fails, a label added or renamed in Gmail reaches Macro only when
// new mail arrives.
#[tokio::test]
async fn a_look_reads_gmails_catalog_only_when_its_window_has_passed() {
    for due in [false, true] {
        let (svc, fake) = make_service(false);
        renamed_in_gmail(&fake);
        fake.0.lock().unwrap().import.catalog_refresh_due = due;
        assert!(matches!(
            svc.process(Ok(input(InboxSyncOperation::LabelCatalog)))
                .await,
            InboxSyncDisposition::DoneDelete
        ));
        let expected = if due {
            vec![
                "claim_catalog_refresh",
                "provider_catalog",
                "catalog",
                "labelled_messages",
                "upsert_catalog",
                "catalog_delegates",
                "refresh_catalog",
            ]
        } else {
            vec!["claim_catalog_refresh"]
        };
        assert_eq!(names(&fake.calls()), expected, "due: {due}");
    }
}

#[tokio::test]
async fn delegates_that_cannot_be_listed_still_leave_the_owner_told() {
    let (svc, fake) = make_service(false);
    renamed_in_gmail(&fake);
    {
        let mut s = fake.0.lock().unwrap();
        s.import.catalog_delegates = vec!["macro|delegate@example.com".into()];
        s.failures.push(("catalog_delegates", 1));
    }
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = fake.calls();
    assert_eq!(catalog_viewers(&calls), vec!["macro|owner@example.com"]);
    assert!(names(&calls).ends_with(&["changes", "accept"]));
}

#[tokio::test]
async fn catalog_compares_each_provider_field_and_retains_the_stored_identity() {
    for field in 0..5 {
        let (svc, fake) = make_service(false);
        {
            let mut s = fake.0.lock().unwrap();
            s.import.history = Some("1".into());
            s.import.catalog_refresh_due = true;
            let old: email_types::service::label::Label = super::fakes::label("same").into();
            let mut new = old.clone();
            new.id = None;
            match field {
                0 => new.name = Some("renamed".into()),
                1 => new.message_list_visibility = None,
                2 => new.label_list_visibility = None,
                3 => new.type_ = None,
                _ => {}
            }
            s.import.catalog = vec![old];
            s.import.provider_catalog = Ok(vec![new]);
        }
        assert!(matches!(
            svc.process(Ok(input(gmail_notification()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        let calls = fake.calls();
        let labels = calls.iter().find_map(|c| {
            if let Call::Import("upsert_catalog", v) = c {
                Some(v)
            } else {
                None
            }
        });
        assert_eq!(labels.is_some(), field != 4);
        if let Some(labels) = labels {
            assert_eq!(labels[0]["id"], Uuid::from_u128(5).to_string());
        }
    }
}

fn rename(fake: &super::fakes::Fake, name: &str) {
    let mut s = fake.0.lock().unwrap();
    s.import.history = Some("1".into());
    s.import.catalog_refresh_due = true;
    let stored: email_types::service::label::Label = super::fakes::label("Label_1").into();
    let mut renamed = stored.clone();
    renamed.name = Some(name.into());
    s.import.catalog = vec![stored];
    s.import.provider_catalog = Ok(vec![renamed]);
    s.import.labelled_messages = vec![
        labelled(1, 21),
        labelled(2, 22),
        // Another message of the first thread.
        labelled(3, 21),
    ];
}

fn labelled(message: u128, thread: u128) -> LabelledMessage {
    LabelledMessage {
        message_id: Uuid::from_u128(message),
        thread_id: Uuid::from_u128(thread),
    }
}

/// The index holds a message's label names, so renaming a label leaves the
/// mail carrying it under its old name until its threads are reindexed. The
/// reindex is queued before the new name is stored.
#[tokio::test]
async fn a_renamed_label_queues_its_threads_before_its_name_is_stored() {
    let (svc, fake) = make_service(false);
    rename(&fake, "Renamed");
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = fake.calls();
    let position = |name: &str| {
        calls
            .iter()
            .position(|c| matches!(c, Call::Import(n, _) if *n == name))
            .unwrap()
    };
    assert_eq!(
        calls[position("labelled_messages")],
        Call::Import(
            "labelled_messages",
            serde_json::json!(["Label_1", Uuid::nil(), 5_000])
        )
    );
    assert_eq!(
        calls[position("reindex_queue")],
        Call::Import(
            "reindex_queue",
            serde_json::json!([
                "macro|owner@example.com",
                [Uuid::from_u128(21), Uuid::from_u128(22)]
            ])
        )
    );
    assert!(position("reindex_queue") < position("upsert_catalog"));
}

/// A label on more messages than one page reads them page by page and queues
/// each thread once.
#[tokio::test]
async fn a_renamed_label_is_read_in_pages() {
    let (svc, fake) = make_service(false);
    rename(&fake, "Renamed");
    fake.0.lock().unwrap().import.labelled_messages = (1..=5_001)
        .map(|message| labelled(message, 100_000 + message / 2))
        .collect();
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = fake.calls();
    let pages: Vec<_> = calls
        .iter()
        .filter_map(|c| match c {
            Call::Import("labelled_messages", request) => Some(request.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(
        pages,
        vec![
            serde_json::json!(["Label_1", Uuid::nil(), 5_000]),
            serde_json::json!(["Label_1", Uuid::from_u128(5_000), 5_000]),
        ]
    );
    let queued: Vec<_> = calls
        .iter()
        .filter_map(|c| match c {
            Call::Import("reindex_queue", request) => Some(request[1].as_array().unwrap().len()),
            _ => None,
        })
        .collect();
    // Messages 1 to 5,001 pair up into threads 100,000 to 102,500.
    assert_eq!(queued, vec![2_501]);
}

/// Adding a label or changing how it is shown changes no indexed name.
#[tokio::test]
async fn a_label_that_keeps_its_name_reindexes_nothing() {
    let (svc, fake) = make_service(false);
    {
        let mut s = fake.0.lock().unwrap();
        s.import.history = Some("1".into());
        s.import.catalog_refresh_due = true;
        let stored: email_types::service::label::Label = super::fakes::label("Label_1").into();
        let mut hidden = stored.clone();
        hidden.label_list_visibility = None;
        s.import.catalog = vec![stored];
        s.import.provider_catalog = Ok(vec![hidden, super::fakes::label("Label_2").into()]);
        s.import.labelled_messages = vec![labelled(1, 21)];
    }
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = names(&fake.calls());
    assert!(calls.contains(&"upsert_catalog"));
    assert!(!calls.contains(&"labelled_messages"));
    assert!(!calls.contains(&"reindex_queue"));
}

/// A rename nothing carries queues nothing and is still stored.
#[tokio::test]
async fn renaming_an_unused_label_queues_nothing() {
    let (svc, fake) = make_service(false);
    rename(&fake, "Renamed");
    fake.0.lock().unwrap().import.labelled_messages = vec![];
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = names(&fake.calls());
    assert!(!calls.contains(&"reindex_queue"));
    assert!(calls.contains(&"upsert_catalog"));
}

/// A rename whose threads cannot be queued keeps its old name, so the next
/// sync finds it again, and the mailbox's sync goes on.
#[tokio::test]
async fn a_rename_that_cannot_be_queued_is_not_stored_and_does_not_stop_the_sync() {
    for step in ["labelled_messages", "reindex_queue"] {
        let (svc, fake) = make_service(false);
        rename(&fake, "Renamed");
        fake.0.lock().unwrap().failures.push((step, 1));
        assert!(matches!(
            svc.process(Ok(input(gmail_notification()))).await,
            InboxSyncDisposition::DoneDelete
        ));
        let calls = names(&fake.calls());
        assert!(!calls.contains(&"upsert_catalog"), "{step}");
        assert!(calls.contains(&"changes"), "{step}");
        assert!(calls.contains(&"accept"), "{step}");
    }
}

/// Other changes to the catalog are stored when a rename is held back.
#[tokio::test]
async fn a_held_back_rename_leaves_the_rest_of_the_catalog_stored() {
    let (svc, fake) = make_service(false);
    rename(&fake, "Renamed");
    {
        let mut s = fake.0.lock().unwrap();
        s.import
            .provider_catalog
            .as_mut()
            .unwrap()
            .push(super::fakes::label("Label_2").into());
        s.failures.push(("reindex_queue", 1));
    }
    assert!(matches!(
        svc.process(Ok(input(gmail_notification()))).await,
        InboxSyncDisposition::DoneDelete
    ));
    let calls = fake.calls();
    let stored = calls
        .iter()
        .find_map(|c| match c {
            Call::Import("upsert_catalog", labels) => Some(labels.as_array().unwrap().clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0]["provider_label_id"], "Label_2");
}
