use super::*;
use email_core::ports::EmailMessageEnqueuer;
use macro_user_id::cowlike::CowLike;

type ExpectedWrite = (&'static [&'static str], &'static [&'static str]);

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts(
            "email_dynamic_query",
            "email_outlook_threads",
            "email_all_mail",
            "email_folders"
        )
    )
)]
async fn gmail_folder_restore_refreshes_all_mail_before_provider_sync(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use super::thread_archive::{RecordingEnqueuer, service_with_enqueuer};
    use email_core::models::mailbox_action::MailboxAction;

    let enqueuer = RecordingEnqueuer::default();
    let service = service_with_enqueuer(pool.clone(), enqueuer.clone());
    let owner = MacroUserIdStr::parse_from_str("macro|mail@example.com")?.into_owned();
    let link = uuid::uuid!("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa");

    // Restoring from Trash and Not spam are moves to the inbox, as Gmail's
    // own buttons make them: INBOX goes on before TRASH or SPAM comes off.
    // Gmail took INBOX away as the mail went to Trash, so taking TRASH off
    // alone would leave it archived.
    let trash_writes: &[ExpectedWrite] = &[(&["INBOX"], &[]), (&[], &["TRASH"])];
    let spam_writes: &[ExpectedWrite] = &[(&["INBOX"], &[]), (&[], &["SPAM"])];
    for (thread, message, provider_id, folder, action, date, in_inbox, labels, expected_writes) in [
        (
            uuid::uuid!("0b000000-0000-0000-0000-000000000103"),
            uuid::uuid!("0c000000-0000-0000-0000-000000000103"),
            "all-mail-message-1-3",
            PreviewViewStandardLabel::Trash,
            MailboxAction::Trashed(false),
            Utc.with_ymd_and_hms(2025, 6, 3, 0, 0, 0).unwrap(),
            true,
            &["INBOX", "Label_Work"][..],
            trash_writes,
        ),
        (
            uuid::uuid!("0b000000-0000-0000-0000-000000000104"),
            uuid::uuid!("0c000000-0000-0000-0000-000000000104"),
            "all-mail-message-1-4",
            PreviewViewStandardLabel::Spam,
            MailboxAction::Junk(false),
            Utc.with_ymd_and_hms(2025, 6, 4, 0, 0, 0).unwrap(),
            true,
            &["INBOX", "Label_Work"][..],
            spam_writes,
        ),
    ] {
        service
            .email_repo()
            .insert_message_labels_batch(&[message], "Label_Work", link)
            .await?;
        let mut tx = pool.begin().await?;
        super::super::thread::update_thread_metadata(&mut tx, thread, link).await?;
        tx.commit().await?;
        assert!(
            service
                .email_repo()
                .thread_by_id(thread)
                .await?
                .unwrap()
                .latest_non_spam_message_ts
                .is_none()
        );

        // Exercise the semantic action and real staged DB write. Repeating
        // a completed restore must not enqueue another write.
        for _ in 0..2 {
            service
                .change_thread_mailbox_state_impl(owner.clone(), thread, action.clone())
                .await?;
        }

        let restored = service.email_repo().thread_by_id(thread).await?.unwrap();
        assert_eq!(restored.latest_non_spam_message_ts, Some(date));
        assert_eq!(restored.inbox_visible, in_inbox);
        let found = service
            .email_repo()
            .labels_by_message_ids(&[message], Some(&owner))
            .await?;
        let mut found: Vec<_> = found[&message]
            .iter()
            .map(|l| l.provider_label_id.as_str())
            .collect();
        found.sort_unstable();
        assert_eq!(found, labels);

        for view in [folder, PreviewViewStandardLabel::All] {
            let rows = service
                .email_repo()
                .previews_for_view_cursor(
                    PreviewCursorQuery {
                        view: PreviewView::StandardLabel(view),
                        link_ids: vec![link],
                        limit: 100,
                        team_id: None,
                        query: Query::new(None, SimpleSortMethod::UpdatedAt, None),
                    },
                    owner.clone(),
                )
                .await?;
            let row = rows.iter().find(|row| row.id == thread);
            if view == PreviewViewStandardLabel::All {
                assert_eq!(
                    row.expect("restored thread belongs in All Mail").sort_ts,
                    date
                );
            } else {
                assert!(row.is_none(), "restored thread leaves its folder");
            }
        }

        let writes = enqueuer.0.lock().unwrap();
        let matching: Vec<_> = writes
            .iter()
            .filter(|write| write.1.iter().any(|(id, _)| *id == message))
            .cloned()
            .collect();
        let expected: Vec<_> = expected_writes
            .iter()
            .map(|(add, remove)| {
                (
                    link,
                    vec![(message, provider_id.to_string())],
                    add.iter().map(|l| l.to_string()).collect::<Vec<_>>(),
                    remove.iter().map(|l| l.to_string()).collect::<Vec<_>>(),
                )
            })
            .collect();
        assert_eq!(matching, expected);
    }
    Ok(())
}

/// Report spam on a Gmail thread in the inbox files it under Spam and takes
/// it out of the inbox, as Gmail's own button does; Not spam on a thread
/// that was never spam leaves an archived thread archived.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts(
            "email_dynamic_query",
            "email_outlook_threads",
            "email_all_mail",
            "email_folders"
        )
    )
)]
async fn gmail_report_spam_moves_the_thread_out_of_the_inbox(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use super::thread_archive::{RecordingEnqueuer, service_with_enqueuer};
    use email_core::models::mailbox_action::MailboxAction;

    let enqueuer = RecordingEnqueuer::default();
    let service = service_with_enqueuer(pool.clone(), enqueuer.clone());
    let owner = MacroUserIdStr::parse_from_str("macro|mail@example.com")?.into_owned();
    let link = uuid::uuid!("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
    let thread = uuid::uuid!("0b000000-0000-0000-0000-000000000101");
    let message = uuid::uuid!("0c000000-0000-0000-0000-000000000101");
    let provider_id = "all-mail-message-1-1".to_string();
    let views = async |view| -> anyhow::Result<bool> {
        let rows = service
            .email_repo()
            .previews_for_view_cursor(
                PreviewCursorQuery {
                    view: PreviewView::StandardLabel(view),
                    link_ids: vec![link],
                    limit: 100,
                    team_id: None,
                    query: Query::new(None, SimpleSortMethod::UpdatedAt, None),
                },
                owner.clone(),
            )
            .await?;
        Ok(rows.iter().any(|row| row.id == thread))
    };

    service
        .change_thread_mailbox_state_impl(owner.clone(), thread, MailboxAction::Junk(false))
        .await?;
    assert!(enqueuer.0.lock().unwrap().is_empty());
    assert!(
        !service
            .email_repo()
            .thread_by_id(thread)
            .await?
            .unwrap()
            .inbox_visible
    );

    service
        .email_repo()
        .insert_message_labels_batch(&[message], "INBOX", link)
        .await?;
    let mut tx = pool.begin().await?;
    super::super::thread::update_thread_metadata(&mut tx, thread, link).await?;
    tx.commit().await?;
    assert!(
        service
            .email_repo()
            .thread_by_id(thread)
            .await?
            .unwrap()
            .inbox_visible
    );

    for _ in 0..2 {
        service
            .change_thread_mailbox_state_impl(owner.clone(), thread, MailboxAction::Junk(true))
            .await?;
    }

    assert!(
        !service
            .email_repo()
            .thread_by_id(thread)
            .await?
            .unwrap()
            .inbox_visible
    );
    let labels = service
        .email_repo()
        .labels_by_message_ids(&[message], Some(&owner))
        .await?;
    assert_eq!(
        labels[&message]
            .iter()
            .map(|l| l.provider_label_id.as_str())
            .collect::<Vec<_>>(),
        ["SPAM"]
    );
    assert!(views(PreviewViewStandardLabel::Spam).await?);
    assert!(!views(PreviewViewStandardLabel::Inbox).await?);
    assert!(!views(PreviewViewStandardLabel::All).await?);
    assert_eq!(
        *enqueuer.0.lock().unwrap(),
        [
            (
                link,
                vec![(message, provider_id.clone())],
                vec!["SPAM".to_string()],
                vec![]
            ),
            (
                link,
                vec![(message, provider_id.clone())],
                vec![],
                vec!["INBOX".to_string()]
            ),
        ]
    );

    // Not spam on the user's own sent mail takes it out of Spam but keeps
    // it out of the inbox, as Move to inbox does.
    enqueuer.0.lock().unwrap().clear();
    sqlx::query!(
        "UPDATE email_messages SET is_sent = true WHERE id = $1",
        message
    )
    .execute(&pool)
    .await?;
    service
        .change_thread_mailbox_state_impl(owner.clone(), thread, MailboxAction::Junk(false))
        .await?;
    assert!(
        !service
            .email_repo()
            .thread_by_id(thread)
            .await?
            .unwrap()
            .inbox_visible
    );
    assert_eq!(
        *enqueuer.0.lock().unwrap(),
        [(
            link,
            vec![(message, provider_id)],
            vec![],
            vec!["SPAM".to_string()]
        )]
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts(
            "email_dynamic_query",
            "email_outlook_threads",
            "email_all_mail",
            "email_folders"
        )
    )
)]
async fn provider_folders_match_messages_before_pagination(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let viewer = MacroUserIdStr::parse_from_str("macro|mail@example.com")?;
    for (link, prefix) in [
        (uuid::uuid!("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"), 100u128),
        (uuid::uuid!("0a000000-0000-0000-0000-000000000001"), 200u128),
    ] {
        let id = |suffix: u128| {
            Uuid::parse_str(&format!("0b000000-0000-0000-0000-{:012}", prefix + suffix)).unwrap()
        };
        for (folder, only, subject) in [
            (PreviewViewStandardLabel::Spam, id(4), "Newer spam"),
            (PreviewViewStandardLabel::Trash, id(3), "Newest trash"),
        ] {
            for filter in [
                None,
                Some(Arc::new(Expr::val(EmailLiteral::CalendarOnly(false)))),
                Some(Arc::new(Expr::val(EmailLiteral::Sender(Email::Complete(
                    macro_user_id::email::EmailStr::parse_from_str("sender@example.com")?
                        .into_owned(),
                ))))),
            ] {
                let first = repo
                    .previews_for_view_cursor(
                        PreviewCursorQuery {
                            view: PreviewView::StandardLabel(folder),
                            link_ids: vec![link],
                            limit: 1,
                            team_id: None,
                            query: Query::new(None, SimpleSortMethod::UpdatedAt, filter.clone()),
                        },
                        viewer.clone(),
                    )
                    .await?;
                assert_eq!(first.len(), 1);
                assert_eq!(first[0].id, id(2));
                assert_eq!(first[0].name.as_deref(), Some(subject));
                // Read state and newer mail outside this folder must not change its cursor.
                sqlx::query!("UPDATE email_threads SET is_read = NOT is_read, updated_at = now() WHERE id = ANY($1)", &[id(2), only]).execute(&pool).await?;
                sqlx::query!("UPDATE email_messages SET internal_date_ts = now() WHERE thread_id = $1 AND subject = 'Mixed normal mail'", id(2)).execute(&pool).await?;
                let next = repo
                    .previews_for_view_cursor(
                        PreviewCursorQuery {
                            view: PreviewView::StandardLabel(folder),
                            link_ids: vec![link],
                            limit: 1,
                            team_id: None,
                            query: Query::new(
                                Some(Cursor {
                                    id: id(2),
                                    limit: 1,
                                    val: CursorVal {
                                        sort_type: SimpleSortMethod::UpdatedAt,
                                        last_val: first[0].sort_ts,
                                    },
                                    filter: filter.clone(),
                                }),
                                SimpleSortMethod::UpdatedAt,
                                filter,
                            ),
                        },
                        viewer.clone(),
                    )
                    .await?;
                assert_eq!(next.len(), 1);
                assert_eq!(next[0].id, only);
            }
        }
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts(
            "email_dynamic_query",
            "email_outlook_threads",
            "email_all_mail",
            "email_folders"
        )
    )
)]
async fn folder_candidates_respect_pending_moves_and_provider_absence(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let link = uuid::uuid!("0a000000-0000-0000-0000-000000000001");
    let command = Uuid::now_v7();
    sqlx::query!("INSERT INTO email_mailbox_commands (id,link_id,generation,actor_id,intent,status) VALUES ($1,$2,1,'macro|mail@example.com','{}','pending')", command, link).execute(&pool).await?;
    // A clean message pending a move enters Trash; both raw-trash messages
    // pending restoration leave it, even before provider confirmation.
    for (message, desired) in [(201, true), (203, false), (206, false)] {
        let message = Uuid::parse_str(&format!("0c000000-0000-0000-0000-{message:012}"))?;
        sqlx::query!("INSERT INTO email_pending_mailbox_state (message_id,attribute,command_id,desired) VALUES ($1,'in_trash',$2,$3)", message, command, serde_json::json!(desired)).execute(&pool).await?;
    }
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let viewer = MacroUserIdStr::parse_from_str("macro|mail@example.com")?;
    let query = || PreviewCursorQuery {
        view: PreviewView::StandardLabel(PreviewViewStandardLabel::Trash),
        link_ids: vec![link],
        limit: 10,
        team_id: None,
        query: Query::new(None, SimpleSortMethod::UpdatedAt, None),
    };
    let rows = repo
        .previews_for_view_cursor(query(), viewer.clone())
        .await?;
    assert_eq!(
        rows.iter().map(|r| r.id).collect::<Vec<_>>(),
        [uuid::uuid!("0b000000-0000-0000-0000-000000000201")]
    );
    sqlx::query!("UPDATE email_messages SET mailbox_state = mailbox_state || '{\"provider_missing\":true}'::jsonb WHERE id = '0c000000-0000-0000-0000-000000000201'").execute(&pool).await?;
    assert!(
        repo.previews_for_view_cursor(query(), viewer)
            .await?
            .is_empty()
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts(
            "email_dynamic_query",
            "email_outlook_threads",
            "email_all_mail",
            "email_folders"
        )
    )
)]
async fn folder_dates_and_shared_scope_use_the_selected_folder(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    let thread = uuid::uuid!("0b000000-0000-0000-0000-000000000202");
    let viewer = MacroUserIdStr::parse_from_str("macro|user1@example.com")?;
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let filter = Arc::new(Expr::and(
        Expr::val(EmailLiteral::Shared(item_filters::SharedEmailFilter::Only)),
        Expr::and(
            Expr::val(EmailLiteral::Sender(Email::Domain(
                "example.com".to_owned(),
            ))),
            Expr::val(EmailLiteral::UpdatedAt(DateLiteral::GreaterThan(
                Utc.with_ymd_and_hms(2025, 6, 4, 12, 0, 0).unwrap(),
            ))),
        ),
    ));
    for sort in [
        SimpleSortMethod::UpdatedAt,
        SimpleSortMethod::ViewedAt,
        SimpleSortMethod::ViewedUpdated,
    ] {
        let query = || PreviewCursorQuery {
            view: PreviewView::StandardLabel(PreviewViewStandardLabel::Spam),
            link_ids: vec![],
            limit: 10,
            team_id: None,
            query: Query::new(None, sort, Some(filter.clone())),
        };
        assert!(
            repo.previews_for_view_cursor(query(), viewer.clone())
                .await?
                .is_empty()
        );
        sqlx::query!("INSERT INTO entity_access (entity_id,entity_type,source_id,source_type,access_level) VALUES ($1,'email_thread',$2,'user','view')",thread,viewer.as_ref()).execute(&pool).await?;
        let rows = repo
            .previews_for_view_cursor(query(), viewer.clone())
            .await?;
        assert_eq!(rows.iter().map(|row| row.id).collect::<Vec<_>>(), [thread]);
        assert_eq!(rows[0].name.as_deref(), Some("Newer spam"));
        sqlx::query!(
            "DELETE FROM entity_access WHERE entity_id = $1 AND source_id = $2",
            thread,
            viewer.as_ref()
        )
        .execute(&pool)
        .await?;
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("email_dynamic_query", "email_outlook_threads", "email_all_mail")
    )
)]
async fn outlook_mailbox_states_report_the_messages_they_change(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use super::thread_archive::{RecordingEnqueuer, service_with_enqueuer};
    use email_core::models::mailbox_action::MailboxAction;

    let service = service_with_enqueuer(pool.clone(), RecordingEnqueuer::default());
    // `email_all_mail` gives the Outlook inbox this owner.
    let owner = MacroUserIdStr::parse_from_str("macro|mail@example.com")?.into_owned();
    let thread = uuid::uuid!("0a000000-0000-0000-0000-0000000000a1");
    // A second received message in the same conversation, also read and in
    // the Inbox.
    sqlx::query(
        "INSERT INTO email_messages (id, thread_id, link_id, provider_id, is_read, is_starred, is_sent, is_draft, has_attachments, internal_date_ts, mailbox_state, created_at, updated_at)
         VALUES ('0a000000-0000-0000-0000-0000000000b3', $1, '0a000000-0000-0000-0000-000000000001', 'outlook-message-3', true, false, false, false, false, '2025-01-02T10:00:00Z',
             '{\"in_inbox\":true,\"in_trash\":false,\"in_junk\":false,\"attention\":\"primary\"}', NOW(), NOW())",
    )
    .bind(thread)
    .execute(&pool)
    .await?;

    let change = |action| service.change_thread_mailbox_state_impl(owner.clone(), thread, action);
    assert_eq!(change(MailboxAction::Flagged(true)).await?, 2);
    // Both are already read: nothing to change.
    assert_eq!(change(MailboxAction::Read(true)).await?, 0);
    assert_eq!(change(MailboxAction::Archived(true)).await?, 2);
    Ok(())
}

/// Search leaves out an Outlook thread trashed in Macro before the
/// projection worker publishes the trash, as it leaves out a Gmail thread
/// whose latest message carries TRASH, and brings it back on a restore.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts("email_dynamic_query", "email_outlook_threads", "email_all_mail")
    )
)]
async fn outlook_trash_leaves_search_before_its_projection_runs(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use email_core::models::mailbox_action::MailboxAction;

    let service = super::thread_unread::service(pool.clone());
    // `email_all_mail` gives the Outlook inbox this owner.
    let owner = MacroUserIdStr::parse_from_str("macro|mail@example.com")?.into_owned();
    let link = uuid::uuid!("0a000000-0000-0000-0000-000000000001");
    let thread = uuid::uuid!("0a000000-0000-0000-0000-0000000000a1");
    let message = uuid::uuid!("0a000000-0000-0000-0000-0000000000b1");
    let searchable = async || -> anyhow::Result<bool> {
        Ok(
            email_thread_summary_core::ThreadSummaryReader::thread_summaries(
                &email_thread_summary_outbound::PgThreadSummaries::new(pool.clone()),
                &[link],
                &[thread],
            )
            .await?
            .contains_key(&thread),
        )
    };
    let unprojected = async || -> anyhow::Result<i64> {
        Ok(sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM email_projection_outbox WHERE link_id = $1 AND payload->>'thread_id' = $2::text",
        )
        .bind(link)
        .bind(thread)
        .fetch_one(&pool)
        .await?)
    };
    assert!(searchable().await?);

    service
        .change_thread_mailbox_state_impl(owner.clone(), thread, MailboxAction::Trashed(true))
        .await?;
    assert_eq!(unprojected().await?, 1);
    assert!(!searchable().await?);

    // Outlook confirms the move: the pending trash gives way to the folder.
    sqlx::query("DELETE FROM email_pending_mailbox_state WHERE message_id = $1")
        .bind(message)
        .execute(&pool)
        .await?;
    sqlx::query(
        "UPDATE email_messages SET mailbox_state = mailbox_state || '{\"in_inbox\":false,\"in_trash\":true}' WHERE id = $1",
    )
    .bind(message)
    .execute(&pool)
    .await?;
    assert!(!searchable().await?);

    service
        .change_thread_mailbox_state_impl(owner, thread, MailboxAction::Trashed(false))
        .await?;
    assert!(searchable().await?);
    Ok(())
}

/// As with Not spam, mail the user sent to others leaves Trash without going
/// to the inbox.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts(
            "email_dynamic_query",
            "email_outlook_threads",
            "email_all_mail",
            "email_folders"
        )
    )
)]
async fn gmail_restore_from_trash_keeps_sent_mail_to_others_out_of_the_inbox(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use super::thread_archive::{RecordingEnqueuer, service_with_enqueuer};
    use email_core::models::mailbox_action::MailboxAction;

    let enqueuer = RecordingEnqueuer::default();
    let service = service_with_enqueuer(pool.clone(), enqueuer.clone());
    let owner = MacroUserIdStr::parse_from_str("macro|mail@example.com")?.into_owned();
    let link = uuid::uuid!("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
    let thread = uuid::uuid!("0b000000-0000-0000-0000-000000000101");
    let message = uuid::uuid!("0c000000-0000-0000-0000-000000000101");
    let provider_id = "all-mail-message-1-1".to_string();
    let recompute = async || -> anyhow::Result<()> {
        let mut tx = pool.begin().await?;
        super::super::thread::update_thread_metadata(&mut tx, thread, link).await?;
        tx.commit().await?;
        Ok(())
    };
    // Trash, then Gmail's sync dropping INBOX as the message gains TRASH.
    let trash_at_gmail = async || -> anyhow::Result<()> {
        service
            .change_thread_mailbox_state_impl(owner.clone(), thread, MailboxAction::Trashed(true))
            .await?;
        service
            .email_repo()
            .delete_message_labels_batch(&[message], "INBOX", link)
            .await?;
        recompute().await?;
        enqueuer.0.lock().unwrap().clear();
        Ok(())
    };
    let inbox_visible = async || -> anyhow::Result<bool> {
        Ok(service
            .email_repo()
            .thread_by_id(thread)
            .await?
            .unwrap()
            .inbox_visible)
    };

    sqlx::query!(
        "UPDATE email_messages SET is_sent = true WHERE id = $1",
        message
    )
    .execute(&pool)
    .await?;
    service
        .email_repo()
        .insert_message_labels_batch(&[message], "INBOX", link)
        .await?;
    recompute().await?;
    trash_at_gmail().await?;
    service
        .change_thread_mailbox_state_impl(owner.clone(), thread, MailboxAction::Trashed(false))
        .await?;
    assert!(!inbox_visible().await?);
    assert_eq!(
        *enqueuer.0.lock().unwrap(),
        [(
            link,
            vec![(message, provider_id)],
            vec![],
            vec!["TRASH".to_string()]
        )]
    );
    Ok(())
}

/// Mail the user sent to themselves counts toward the inbox, so Restore and
/// Not spam bring its thread back there, as Gmail's own buttons do: the
/// INBOX write goes first, then the folder's.
async fn restore_mail_sent_to_yourself(
    pool: Pool<Postgres>,
    into: email_core::models::mailbox_action::MailboxAction,
    out: email_core::models::mailbox_action::MailboxAction,
    folder: &str,
) -> anyhow::Result<()> {
    use super::thread_archive::{RecordingEnqueuer, service_with_enqueuer};

    let enqueuer = RecordingEnqueuer::default();
    let service = service_with_enqueuer(pool.clone(), enqueuer.clone());
    let owner = MacroUserIdStr::parse_from_str("macro|mail@example.com")?.into_owned();
    let provider_id = "all-mail-message-1-1".to_string();
    let inbox_visible = async || -> anyhow::Result<bool> {
        Ok(service
            .email_repo()
            .thread_by_id(FOLDER_THREAD)
            .await?
            .unwrap()
            .inbox_visible)
    };

    sqlx::query!(
        "UPDATE email_messages SET is_sent = true WHERE id = $1",
        FOLDER_MESSAGE
    )
    .execute(&pool)
    .await?;
    sqlx::query(
        "INSERT INTO email_message_recipients (message_id, contact_id, recipient_type)
         VALUES ($1, '0d000000-0000-0000-0000-000000000001', 'TO')",
    )
    .bind(FOLDER_MESSAGE)
    .execute(&pool)
    .await?;
    put_folder_thread_in_inbox(&pool).await?;
    assert!(inbox_visible().await?);

    service
        .change_thread_mailbox_state_impl(owner.clone(), FOLDER_THREAD, into)
        .await?;
    // Gmail's sync drops INBOX as the message gains the folder's label.
    service
        .email_repo()
        .delete_message_labels_batch(&[FOLDER_MESSAGE], "INBOX", FOLDER_LINK)
        .await?;
    let mut tx = pool.begin().await?;
    super::super::thread::update_thread_metadata(&mut tx, FOLDER_THREAD, FOLDER_LINK).await?;
    tx.commit().await?;
    assert!(!inbox_visible().await?);
    enqueuer.0.lock().unwrap().clear();

    service
        .change_thread_mailbox_state_impl(owner.clone(), FOLDER_THREAD, out)
        .await?;
    assert!(inbox_visible().await?);
    assert_eq!(
        *enqueuer.0.lock().unwrap(),
        [
            (
                FOLDER_LINK,
                vec![(FOLDER_MESSAGE, provider_id.clone())],
                vec!["INBOX".to_string()],
                vec![]
            ),
            (
                FOLDER_LINK,
                vec![(FOLDER_MESSAGE, provider_id)],
                vec![],
                vec![folder.to_string()]
            ),
        ]
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts(
            "email_dynamic_query",
            "email_outlook_threads",
            "email_all_mail",
            "email_folders"
        )
    )
)]
async fn gmail_restore_from_trash_brings_mail_sent_to_yourself_back_to_the_inbox(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use email_core::models::mailbox_action::MailboxAction;
    restore_mail_sent_to_yourself(
        pool,
        MailboxAction::Trashed(true),
        MailboxAction::Trashed(false),
        "TRASH",
    )
    .await
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts(
            "email_dynamic_query",
            "email_outlook_threads",
            "email_all_mail",
            "email_folders"
        )
    )
)]
async fn gmail_not_spam_brings_mail_sent_to_yourself_back_to_the_inbox(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use email_core::models::mailbox_action::MailboxAction;
    restore_mail_sent_to_yourself(
        pool,
        MailboxAction::Junk(true),
        MailboxAction::Junk(false),
        "SPAM",
    )
    .await
}

/// Trash takes the thread out of the inbox in Macro at once, as Gmail does
/// at Gmail, so an Undo made before Gmail's sync arrives still has an INBOX
/// write to send and brings the thread back to the inbox, not to Archived.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts(
            "email_dynamic_query",
            "email_outlook_threads",
            "email_all_mail",
            "email_folders"
        )
    )
)]
async fn gmail_trash_and_an_early_undo_move_the_thread_out_of_and_back_to_the_inbox(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use super::thread_archive::{RecordingEnqueuer, service_with_enqueuer};
    use email_core::models::mailbox_action::MailboxAction;

    let enqueuer = RecordingEnqueuer::default();
    let service = service_with_enqueuer(pool.clone(), enqueuer.clone());
    let owner = MacroUserIdStr::parse_from_str("macro|mail@example.com")?.into_owned();
    let link = uuid::uuid!("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
    let thread = uuid::uuid!("0b000000-0000-0000-0000-000000000101");
    let message = uuid::uuid!("0c000000-0000-0000-0000-000000000101");
    let write = |add: &[&str], remove: &[&str]| {
        (
            link,
            vec![(message, "all-mail-message-1-1".to_string())],
            add.iter().map(|l| l.to_string()).collect::<Vec<_>>(),
            remove.iter().map(|l| l.to_string()).collect::<Vec<_>>(),
        )
    };
    let state = async || -> anyhow::Result<(bool, Vec<String>)> {
        let visible = service
            .email_repo()
            .thread_by_id(thread)
            .await?
            .unwrap()
            .inbox_visible;
        let labels = service
            .email_repo()
            .labels_by_message_ids(&[message], Some(&owner))
            .await?;
        let mut labels: Vec<_> = labels[&message]
            .iter()
            .map(|l| l.provider_label_id.clone())
            .collect();
        labels.sort_unstable();
        Ok((visible, labels))
    };
    service
        .email_repo()
        .insert_message_labels_batch(&[message], "INBOX", link)
        .await?;
    let mut tx = pool.begin().await?;
    super::super::thread::update_thread_metadata(&mut tx, thread, link).await?;
    tx.commit().await?;

    service
        .change_thread_mailbox_state_impl(owner.clone(), thread, MailboxAction::Trashed(true))
        .await?;
    assert_eq!(state().await?, (false, vec!["TRASH".to_string()]));
    assert_eq!(
        *enqueuer.0.lock().unwrap(),
        [write(&["TRASH"], &[]), write(&[], &["INBOX"])]
    );

    enqueuer.0.lock().unwrap().clear();
    service
        .change_thread_mailbox_state_impl(owner.clone(), thread, MailboxAction::Trashed(false))
        .await?;
    assert_eq!(state().await?, (true, vec!["INBOX".to_string()]));
    assert_eq!(
        *enqueuer.0.lock().unwrap(),
        [write(&["INBOX"], &[]), write(&[], &["TRASH"])]
    );
    Ok(())
}

/// Records Gmail writes, and holds the first one that adds `held` until the
/// test releases it, as a Trash whose request is still running when its Undo
/// arrives.
#[derive(Clone)]
struct HeldEnqueuer {
    recording: super::thread_archive::RecordingEnqueuer,
    held: &'static str,
    holding: Arc<std::sync::atomic::AtomicBool>,
    reached: Arc<tokio::sync::Notify>,
    release: Arc<tokio::sync::Notify>,
}

impl HeldEnqueuer {
    fn new(held: &'static str) -> Self {
        Self {
            recording: Default::default(),
            held,
            holding: Default::default(),
            reached: Default::default(),
            release: Default::default(),
        }
    }
}

impl EmailMessageEnqueuer for HeldEnqueuer {
    type Err = anyhow::Error;
    const MAX_LABEL_WRITE_MESSAGES: usize = 1000;
    async fn enqueue_scheduled_message(
        &self,
        _: Uuid,
        _: Uuid,
        _: Option<i32>,
    ) -> anyhow::Result<()> {
        unreachable!()
    }
    async fn enqueue_gmail_ops_modify_labels_batch(
        &self,
        link_id: Uuid,
        messages: Vec<(Uuid, String)>,
        labels_to_add: Vec<String>,
        labels_to_remove: Vec<String>,
        pending_write_id: Uuid,
    ) -> anyhow::Result<()> {
        if labels_to_add.iter().any(|label| label == self.held)
            && !self.holding.swap(true, std::sync::atomic::Ordering::SeqCst)
        {
            self.reached.notify_one();
            self.release.notified().await;
        }
        self.recording
            .enqueue_gmail_ops_modify_labels_batch(
                link_id,
                messages,
                labels_to_add,
                labels_to_remove,
                pending_write_id,
            )
            .await
    }
    async fn enqueue_gmail_ops_block_sender(&self, _: Uuid, _: String) -> anyhow::Result<()> {
        unreachable!()
    }
    async fn enqueue_gmail_ops_unblock_sender(&self, _: Uuid, _: String) -> anyhow::Result<()> {
        unreachable!()
    }
}

const FOLDER_LINK: Uuid = uuid::uuid!("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
const FOLDER_THREAD: Uuid = uuid::uuid!("0b000000-0000-0000-0000-000000000101");
const FOLDER_MESSAGE: Uuid = uuid::uuid!("0c000000-0000-0000-0000-000000000101");

/// Puts the fixture thread in the inbox.
async fn put_folder_thread_in_inbox(pool: &PgPool) -> anyhow::Result<()> {
    super::super::label::insert_message_labels_batch(pool, &[FOLDER_MESSAGE], "INBOX", FOLDER_LINK)
        .await?;
    let mut tx = pool.begin().await?;
    super::super::thread::update_thread_metadata(&mut tx, FOLDER_THREAD, FOLDER_LINK).await?;
    tx.commit().await?;
    Ok(())
}

/// Whether the fixture thread shows in the inbox, its message's labels, and
/// where Gmail will leave each label: only the newest pending write of a
/// label is sent.
async fn folder_thread_state(
    pool: &PgPool,
    owner: &MacroUserIdStr<'static>,
) -> anyhow::Result<(bool, Vec<String>, Vec<(String, bool)>)> {
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let visible = repo
        .thread_by_id(FOLDER_THREAD)
        .await?
        .unwrap()
        .inbox_visible;
    let mut labels: Vec<_> = repo
        .labels_by_message_ids(&[FOLDER_MESSAGE], Some(owner))
        .await?
        .remove(&FOLDER_MESSAGE)
        .unwrap_or_default()
        .into_iter()
        .map(|label| label.provider_label_id)
        .collect();
    labels.sort_unstable();
    let gmail = sqlx::query_as::<_, (String, bool)>(
        "SELECT DISTINCT ON (provider_label_id) provider_label_id, label_present
         FROM email_gmail_pending_label_writes WHERE message_id = $1
         ORDER BY provider_label_id, seq DESC",
    )
    .bind(FOLDER_MESSAGE)
    .fetch_all(pool)
    .await?;
    Ok((visible, labels, gmail))
}

/// Trash or Report spam, and its Undo sent while the first is still running:
/// the Undo decides from what the whole move left, so the thread comes back
/// to the inbox in Macro and at Gmail instead of ending in neither.
async fn undo_sent_while_a_gmail_move_runs(
    pool: Pool<Postgres>,
    folder: &'static str,
    action: fn(bool) -> email_core::models::mailbox_action::MailboxAction,
) -> anyhow::Result<()> {
    use super::thread_archive::service_with_enqueuer;

    let enqueuer = HeldEnqueuer::new(folder);
    let service = service_with_enqueuer(pool.clone(), enqueuer.clone());
    let owner = MacroUserIdStr::parse_from_str("macro|mail@example.com")?.into_owned();
    put_folder_thread_in_inbox(&pool).await?;

    let undo = async {
        enqueuer.reached.notified().await;
        let undone = service
            .change_thread_mailbox_state_impl(owner.clone(), FOLDER_THREAD, action(false))
            .await;
        enqueuer.release.notify_one();
        undone
    };
    let (moved, undone) = tokio::join!(
        service.change_thread_mailbox_state_impl(owner.clone(), FOLDER_THREAD, action(true)),
        undo
    );
    moved?;
    undone?;

    assert_eq!(
        folder_thread_state(&pool, &owner).await?,
        (
            true,
            vec!["INBOX".to_string()],
            vec![("INBOX".to_string(), true), (folder.to_string(), false)]
        )
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts(
            "email_dynamic_query",
            "email_outlook_threads",
            "email_all_mail",
            "email_folders"
        )
    )
)]
async fn gmail_undo_sent_while_its_trash_runs_brings_the_thread_back_to_the_inbox(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use email_core::models::mailbox_action::MailboxAction;
    undo_sent_while_a_gmail_move_runs(pool, "TRASH", MailboxAction::Trashed).await
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts(
            "email_dynamic_query",
            "email_outlook_threads",
            "email_all_mail",
            "email_folders"
        )
    )
)]
async fn gmail_not_spam_sent_while_its_report_runs_brings_the_thread_back_to_the_inbox(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use email_core::models::mailbox_action::MailboxAction;
    undo_sent_while_a_gmail_move_runs(pool, "SPAM", MailboxAction::Junk).await
}

/// A restore that arrives while a Trash holds the thread waits for it before
/// reading the thread, so it sees the thread in Trash and puts it back in the
/// inbox; read before the Trash committed, it would skip the INBOX write.
/// Counts the requests for a thread's label-write lock.
struct LockRequests(tokio::sync::watch::Sender<usize>);

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for LockRequests {
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        _id: &tracing::span::Id,
        _ctx: tracing_subscriber::layer::Context<'_, S>,
    ) {
        if attrs.metadata().name() == "lock_thread_label_writes" {
            self.0.send_modify(|requests| *requests += 1);
        }
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../../fixtures",
        scripts(
            "email_dynamic_query",
            "email_outlook_threads",
            "email_all_mail",
            "email_folders"
        )
    )
)]
async fn gmail_restore_waits_for_a_trash_that_holds_the_thread(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    use super::thread_archive::{RecordingEnqueuer, service_with_enqueuer};
    use email_core::models::mailbox_action::MailboxAction;
    use std::time::Duration;
    use tracing_subscriber::layer::SubscriberExt;

    let service = service_with_enqueuer(pool.clone(), RecordingEnqueuer::default());
    let owner = MacroUserIdStr::parse_from_str("macro|mail@example.com")?.into_owned();
    put_folder_thread_in_inbox(&pool).await?;
    let (lock_requests, mut lock_requested) = tokio::sync::watch::channel(0);
    let _guard = tracing::subscriber::set_default(
        tracing_subscriber::registry().with(LockRequests(lock_requests)),
    );

    // A Trash's writes, staged under the thread's lock and not yet committed.
    let mut trash = pool.begin().await?;
    email_labels_core::statements::LabelStatements::lock_thread_label_writes(
        &mut email_labels_outbound::PgLabelState(&mut trash),
        &[FOLDER_THREAD],
    )
    .await?;
    super::super::label::insert_message_labels_batch(
        &mut *trash,
        &[FOLDER_MESSAGE],
        "TRASH",
        FOLDER_LINK,
    )
    .await?;
    super::super::label::delete_message_labels_batch(
        &mut *trash,
        &[FOLDER_MESSAGE],
        "INBOX",
        FOLDER_LINK,
    )
    .await?;

    // Another test thread can register the lock's callsite against no
    // subscriber, caching "never"; the Trash's request registered it by now.
    tracing::callsite::rebuild_interest_cache();
    let asked_before = *lock_requested.borrow_and_update();
    let restore = service.change_thread_mailbox_state_impl(
        owner.clone(),
        FOLDER_THREAD,
        MailboxAction::Trashed(false),
    );
    let commit_once_the_restore_asks_for_the_lock = async {
        tokio::time::timeout(
            Duration::from_secs(10),
            lock_requested.wait_for(|asked| *asked > asked_before),
        )
        .await
        .map_err(|_| anyhow::anyhow!("the restore never asked for the thread's lock"))??;
        trash.commit().await.map_err(anyhow::Error::from)
    };
    let (restored, committed) = tokio::join!(restore, commit_once_the_restore_asks_for_the_lock);
    committed?;
    restored?;

    let (visible, labels, _) = folder_thread_state(&pool, &owner).await?;
    assert_eq!((visible, labels), (true, vec!["INBOX".to_string()]));
    Ok(())
}
