//! A batch of thread pages reads each page as its own read does, and looks
//! up what the pages' messages share once for the whole batch.

use self::counting_repo::CountingRepo;
use super::*;
use crate::domain::models::{CreateDraftInput, Message, ParsedMessage};
use crate::domain::ports::{MessagePageRequest, NoOpEnqueuer, ThreadPageLoad};
use crate::domain::service::EmailServiceImpl;
use crate::domain::shared_thread_replies::{ReplyTargetInboxFuture, SharedThreadReplyAccess};
use crm::domain::service::NoOpCrmService;
use entity_access::domain::models::{
    AccessLevel, Entity, EntityAccessAuth, EntityAccessReceipt, EntityPermission, EntityType,
    ViewAccessLevel,
};
use frecency::{domain::services::FrecencyQueryServiceImpl, outbound::postgres::FrecencyPgStorage};
use macro_event_broker::NoopMacroEventBroker;

mod counting_repo;

const OWNER_INBOX: Uuid = uuid::uuid!("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa");
const READER_INBOX: Uuid = uuid::uuid!("dddddddd-dddd-dddd-dddd-dddddddddddd");
const THREAD: Uuid = uuid::uuid!("11111111-1111-1111-1111-111111111111");
const OTHER_THREAD: Uuid = uuid::uuid!("22222222-2222-2222-2222-222222222222");
const DRAFT_ONLY_THREAD: Uuid = uuid::uuid!("33333333-3333-3333-3333-333333333333");
const MISSING_THREAD: Uuid = uuid::uuid!("44444444-4444-4444-4444-444444444444");
const PARENT: Uuid = uuid::uuid!("ee000001-0000-0000-0000-000000000001");
const OWNER_DRAFT: Uuid = uuid::uuid!("ee000002-0000-0000-0000-000000000002");
const OTHER_MESSAGE: Uuid = uuid::uuid!("ee000003-0000-0000-0000-000000000003");
const OWNER_MOVED_DRAFT: Uuid = uuid::uuid!("ee000005-0000-0000-0000-000000000005");
/// The owner's own label: only the owner reads it.
const WORK_LABEL: Uuid = uuid::uuid!("bb000003-0000-0000-0000-000000000003");

/// Grants a reply into `inbox` for any message, as an edit share would.
struct GrantsInbox(Uuid);

impl SharedThreadReplyAccess for GrantsInbox {
    fn reply_target_inbox<'a>(
        &'a self,
        _actor: &'a MacroUserIdStr<'static>,
        _message_id: Uuid,
    ) -> ReplyTargetInboxFuture<'a> {
        let inbox = self.0;
        Box::pin(async move { Ok(Some(inbox)) })
    }
}

type Service = EmailServiceImpl<
    CountingRepo,
    FrecencyQueryServiceImpl<FrecencyPgStorage>,
    NoOpEnqueuer,
    NoOpCrmService,
    (),
>;

fn service(pool: Pool<Postgres>, repo: CountingRepo) -> Service {
    EmailServiceImpl {
        sender_provider: Arc::new(crate::domain::senders::UnavailableEmailSenderProvider),
        shared_thread_replies: Arc::new(GrantsInbox(OWNER_INBOX)),
        email_repo: repo,
        frecency_service: FrecencyQueryServiceImpl::new(FrecencyPgStorage::new(pool)),
        enqueuer: NoOpEnqueuer,
        crm_service: NoOpCrmService,
        entity_access_management_service: (),
        macro_event_broker: NoopMacroEventBroker,
        sent_undo_delay_secs: 5,
    }
}

/// The person who owns the fixture's inboxes.
async fn owner(pool: &Pool<Postgres>) -> MacroUserIdStr<'static> {
    let owner = sqlx::query_scalar!(
        "SELECT macro_id FROM email_links WHERE id = $1",
        OWNER_INBOX
    )
    .fetch_one(pool)
    .await
    .unwrap();
    MacroUserIdStr::parse_from_str(&owner).unwrap().into_owned()
}

fn reader() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user2@example.com").unwrap()
}

fn page(
    viewer: MacroUserIdStr<'static>,
    access_level: AccessLevel,
    thread: Uuid,
    offset: i64,
    limit: i64,
) -> MessagePageRequest {
    MessagePageRequest {
        receipt: EntityAccessReceipt::<ViewAccessLevel>::try_new(
            EntityAccessAuth::Authenticated(viewer),
            Entity {
                entity_type: EntityType::EmailThread,
                entity_id: thread.to_string(),
            },
            EntityPermission::AccessLevel { access_level },
        )
        .unwrap(),
        offset,
        limit,
    }
}

/// The fixture's threads, plus a second person with an inbox of their own
/// who saved a reply to the shared thread, a label of the owner's own on the
/// parent message, and an attachment flag on the other thread's message.
/// Returns the reader's reply draft.
async fn seed(pool: &Pool<Postgres>) -> anyhow::Result<Uuid> {
    sqlx::query!(
        "INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active, created_at, updated_at)
         VALUES ($1, 'macro|user2@example.com', 'fa-user-2', 'user2@example.com', 'GMAIL', true, NOW(), NOW())",
        READER_INBOX
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_labels (id, link_id, provider_label_id, name, message_list_visibility, label_list_visibility, type, created_at)
         VALUES ($1, $2, 'Label_1', 'Work', 'Show', 'LabelShow', 'User', NOW())",
        WORK_LABEL,
        OWNER_INBOX
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        "INSERT INTO email_message_labels (message_id, label_id) VALUES ($1, $2)",
        PARENT,
        WORK_LABEL
    )
    .execute(pool)
    .await?;
    sqlx::query!(
        "UPDATE email_messages SET has_attachments = true WHERE id = $1",
        OTHER_MESSAGE
    )
    .execute(pool)
    .await?;

    let reply = CreateDraftInput {
        frozen_signature_html: None,
        draft_generation: 0,
        sender_email: None,
        db_id: None,
        provider_id: None,
        replying_to_id: Some(PARENT),
        provider_thread_id: None,
        thread_db_id: None,
        subject: "Re: Hello World".to_string(),
        to: vec![],
        cc: vec![],
        bcc: vec![],
        body_text: Some("Replying from my own inbox".to_string()),
        body_html: None,
        body_macro: None,
        headers_json: None,
        send_time: None,
        include_signature: None,
        actor: None,
        draft_client_binding: None,
        thread_client_binding: None,
    };
    let saved = service(
        pool.clone(),
        CountingRepo::new(EmailPgRepo::new(pool.clone())),
    )
    .save_draft_for_user_impl(reader(), Some(READER_INBOX), reply)
    .await?;
    Ok(saved.draft.db_id)
}

/// Pages for the owner, an editor and a viewer of one thread, two pages of
/// one thread, another thread, a missing thread and the draft-only thread.
fn requests(owner: &MacroUserIdStr<'static>) -> Vec<MessagePageRequest> {
    vec![
        page(owner.clone(), AccessLevel::Owner, THREAD, 0, 20),
        page(reader(), AccessLevel::Edit, THREAD, 0, 20),
        page(reader(), AccessLevel::View, THREAD, 0, 20),
        page(owner.clone(), AccessLevel::Owner, OTHER_THREAD, 0, 20),
        page(owner.clone(), AccessLevel::Owner, THREAD, 1, 1),
        page(owner.clone(), AccessLevel::Owner, OTHER_THREAD, 20, 20),
        page(owner.clone(), AccessLevel::Owner, MISSING_THREAD, 0, 20),
        page(owner.clone(), AccessLevel::Owner, DRAFT_ONLY_THREAD, 0, 20),
    ]
}

async fn full_pages(
    service: &Service,
    requests: Vec<MessagePageRequest>,
) -> Vec<ThreadPageLoad<Vec<Message>>> {
    service
        .thread_pages_full(requests)
        .await
        .into_iter()
        .map(|load| load.map(|thread| thread.messages))
        .collect()
}

async fn parsed_pages(
    service: &Service,
    requests: Vec<MessagePageRequest>,
) -> Vec<ThreadPageLoad<Vec<ParsedMessage>>> {
    service
        .thread_pages_parsed(requests)
        .await
        .into_iter()
        .map(|load| load.map(|page| page.messages))
        .collect()
}

/// What a page load says, comparable across reads.
fn outcome<M: std::fmt::Debug>(load: ThreadPageLoad<Vec<M>>) -> String {
    match load {
        ThreadPageLoad::Found(messages) => format!("found {messages:?}"),
        ThreadPageLoad::Missing => "missing".to_owned(),
        ThreadPageLoad::Failed(error) => format!("failed: {error}"),
    }
}

fn single_outcome<M: std::fmt::Debug>(result: Result<Option<Vec<M>>, EmailErr>) -> String {
    match result {
        Ok(Some(messages)) => format!("found {messages:?}"),
        Ok(None) => "missing".to_owned(),
        Err(error) => format!("failed: {error}"),
    }
}

fn ids_and_labels(load: &ThreadPageLoad<Vec<Message>>) -> Vec<(Uuid, Vec<String>)> {
    let ThreadPageLoad::Found(messages) = load else {
        panic!("expected a page, got {load:?}");
    };
    let mut found: Vec<_> = messages
        .iter()
        .map(|message| {
            let mut labels: Vec<_> = message
                .labels
                .iter()
                .filter_map(|label| label.name.clone())
                .collect();
            labels.sort();
            (message.db_id, labels)
        })
        .collect();
    found.sort();
    found
}

fn parsed_ids_and_labels(load: &ThreadPageLoad<Vec<ParsedMessage>>) -> Vec<(Uuid, Vec<String>)> {
    let ThreadPageLoad::Found(messages) = load else {
        panic!("expected a page, got {load:?}");
    };
    let mut found: Vec<_> = messages
        .iter()
        .map(|message| {
            let mut labels: Vec<_> = message
                .labels
                .iter()
                .map(|label| label.name.clone())
                .collect();
            labels.sort();
            (message.db_id, labels)
        })
        .collect();
    found.sort();
    found
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn a_batch_reads_each_page_as_its_own_read_does(pool: Pool<Postgres>) -> anyhow::Result<()> {
    let reader_reply = seed(&pool).await?;
    let owner = owner(&pool).await;
    let mut repo = CountingRepo::new(EmailPgRepo::new(pool.clone()));
    repo.failing_thread = Some(DRAFT_ONLY_THREAD);
    let service = service(pool, repo);

    let full = full_pages(&service, requests(&owner)).await;
    let parsed = parsed_pages(&service, requests(&owner)).await;

    let inbox = || vec!["INBOX".to_owned(), "SENT".to_owned()];
    let owners_parent = (
        PARENT,
        vec!["INBOX".to_owned(), "SENT".to_owned(), "Work".to_owned()],
    );
    let mut editors_page = vec![(PARENT, inbox()), (reader_reply, vec![])];
    editors_page.sort();
    let expected = [
        (
            0,
            vec![
                owners_parent.clone(),
                (OWNER_DRAFT, vec![]),
                (OWNER_MOVED_DRAFT, vec![]),
            ],
            "the owner sees their drafts, the one moved to their other inbox, and their label",
        ),
        (
            1,
            editors_page,
            "an editor sees their own reply draft and no label of the owner's",
        ),
        (2, vec![(PARENT, inbox())], "a viewer sees no drafts"),
        (
            3,
            vec![(OTHER_MESSAGE, vec!["INBOX".to_owned()])],
            "another thread's page",
        ),
        (
            4,
            vec![owners_parent, (OWNER_MOVED_DRAFT, vec![])],
            "the second page holds the parent, so the reply moved to another inbox follows it",
        ),
    ];
    for (index, page, reason) in expected {
        assert_eq!(ids_and_labels(&full[index]), page, "full: {reason}");
        assert_eq!(
            parsed_ids_and_labels(&parsed[index]),
            page,
            "parsed: {reason}"
        );
    }
    assert!(matches!(&full[5], ThreadPageLoad::Found(messages) if messages.is_empty()));
    assert!(matches!(&parsed[5], ThreadPageLoad::Found(messages) if messages.is_empty()));
    assert!(matches!(full[6], ThreadPageLoad::Missing));
    assert!(matches!(parsed[6], ThreadPageLoad::Missing));
    assert!(matches!(full[7], ThreadPageLoad::Failed(_)));
    assert!(matches!(parsed[7], ThreadPageLoad::Failed(_)));

    let full_outcomes: Vec<_> = full.into_iter().map(outcome::<Message>).collect();
    let parsed_outcomes: Vec<_> = parsed.into_iter().map(outcome::<ParsedMessage>).collect();
    for (index, request) in requests(&owner).into_iter().enumerate() {
        let MessagePageRequest {
            receipt,
            offset,
            limit,
        } = request;
        assert_eq!(
            full_outcomes[index],
            single_outcome(
                service
                    .get_thread_with_messages_impl(receipt.clone(), offset, limit)
                    .await
                    .map(|thread| thread.map(|thread| thread.messages))
            ),
            "full page {index}"
        );
        assert_eq!(
            parsed_outcomes[index],
            single_outcome(
                service
                    .get_thread_parsed_impl(receipt, offset, limit)
                    .await
                    .map(|thread| thread.map(|thread| thread.messages))
            ),
            "parsed page {index}"
        );
    }
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn a_batch_runs_each_message_lookup_once(pool: Pool<Postgres>) -> anyhow::Result<()> {
    seed(&pool).await?;
    let owner = owner(&pool).await;
    let service = service(pool.clone(), CountingRepo::new(EmailPgRepo::new(pool)));

    full_pages(&service, requests(&owner)).await;

    let repo = &service.email_repo;
    for (method, calls) in [
        // Once per viewer: the owner and the reader.
        ("inboxes_for_macro_id", 2),
        ("thread_by_id", 8),
        // Not for the missing thread.
        ("messages_by_thread_id_paginated", 7),
        ("senders_by_message_ids", 1),
        ("recipients_by_message_ids", 1),
        // Once per reader of labels.
        ("labels_by_message_ids", 2),
        ("scheduled_sends_by_message_ids", 1),
        ("attachments_by_message_ids", 1),
        ("draft_attachments_by_message_ids", 1),
        ("forwarded_attachments_by_message_ids", 1),
        ("calendar_invitations_by_message_ids", 1),
        ("message_operation_facts", 1),
    ] {
        assert_eq!(repo.calls(method), calls, "{method}");
    }
    let full_in_flight = repo.most_in_flight();

    repo.reset();
    parsed_pages(&service, requests(&owner)).await;
    for (method, calls) in [
        ("senders_by_message_ids", 1),
        ("recipients_by_message_ids", 1),
        ("labels_by_message_ids", 2),
        ("scheduled_sends_by_message_ids", 0),
        ("message_operation_facts", 0),
        ("labels_by_thread_ids", 0),
    ] {
        assert_eq!(repo.calls(method), calls, "{method}");
    }
    let parsed_in_flight = repo.most_in_flight();

    // At most four threads read their own rows at a time, one query each,
    // and the shared lookups run at most two at a time. This bounds the peak;
    // it does not prove four ran at once.
    assert!(
        full_in_flight <= 4 && parsed_in_flight <= 4,
        "{full_in_flight} full and {parsed_in_flight} parsed repository calls ran at once"
    );
    Ok(())
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn a_bad_row_fails_only_its_own_thread(pool: Pool<Postgres>) -> anyhow::Result<()> {
    seed(&pool).await?;
    let owner = owner(&pool).await;
    let mut repo = CountingRepo::new(EmailPgRepo::new(pool.clone()));
    // The other thread's message shares the batch's one lookup group with
    // every other page's messages.
    repo.failing_message = Some(OTHER_MESSAGE);
    let service = service(pool, repo);

    let full = full_pages(&service, requests(&owner)).await;
    let parsed = parsed_pages(&service, requests(&owner)).await;

    for (index, (full, parsed)) in full.iter().zip(&parsed).enumerate() {
        let expected = match index {
            3 => "failed",
            6 => "missing",
            _ => "found",
        };
        for (hydration, outcome) in [
            ("full", outcome_kind(full)),
            ("parsed", outcome_kind(parsed)),
        ] {
            assert_eq!(outcome, expected, "{hydration} page {index}");
        }
    }
    assert!(matches!(&full[0], ThreadPageLoad::Found(messages) if messages.len() == 3));
    assert!(matches!(&parsed[1], ThreadPageLoad::Found(messages) if messages.len() == 2));
    Ok(())
}

fn outcome_kind<T>(load: &ThreadPageLoad<T>) -> &'static str {
    match load {
        ThreadPageLoad::Found(_) => "found",
        ThreadPageLoad::Missing => "missing",
        ThreadPageLoad::Failed(_) => "failed",
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../fixtures", scripts("email_draft"))
)]
async fn a_backfill_page_of_fifty_threads_runs_a_bounded_number_of_queries(
    pool: Pool<Postgres>,
) -> anyhow::Result<()> {
    // 50 threads of 20 messages each, every message with a sender, a
    // recipient and a label, as a streamed sync page asks for them.
    let threads: Vec<Uuid> = sqlx::query_scalar!(
        r#"INSERT INTO email_threads (id, link_id, inbox_visible, is_read, created_at, updated_at)
           SELECT gen_random_uuid(), $1, true, true, NOW(), NOW() FROM generate_series(1, 50)
           RETURNING id"#,
        OWNER_INBOX
    )
    .fetch_all(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO email_messages (id, thread_id, link_id, from_contact_id, subject, is_read, is_sent, is_draft, has_attachments, internal_date_ts, created_at, updated_at)
           SELECT gen_random_uuid(), thread_id, $2, 'c0000001-0000-0000-0000-000000000001', 'Hello', true, false, false, false,
                  NOW() - make_interval(mins => n), NOW(), NOW()
           FROM unnest($1::uuid[]) AS threads(thread_id), generate_series(1, 20) AS n"#,
        &threads,
        OWNER_INBOX
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO email_message_recipients (message_id, contact_id, recipient_type, name)
           SELECT id, 'c0000002-0000-0000-0000-000000000002', 'TO', NULL FROM email_messages WHERE thread_id = ANY($1)"#,
        &threads
    )
    .execute(&pool)
    .await?;
    sqlx::query!(
        r#"INSERT INTO email_message_labels (message_id, label_id)
           SELECT id, 'bb000001-0000-0000-0000-000000000001' FROM email_messages WHERE thread_id = ANY($1)"#,
        &threads
    )
    .execute(&pool)
    .await?;

    let owner = owner(&pool).await;
    let service = service(pool.clone(), CountingRepo::new(EmailPgRepo::new(pool)));
    let requests: Vec<_> = threads
        .iter()
        .map(|thread| page(owner.clone(), AccessLevel::Owner, *thread, 0, 20))
        .collect();

    let pages = full_pages(&service, requests).await;

    let messages: usize = pages
        .iter()
        .map(|page| match page {
            ThreadPageLoad::Found(messages) => messages.len(),
            other => panic!("expected a page, got {other:?}"),
        })
        .sum();
    assert_eq!(messages, 1_000);
    let repo = &service.email_repo;
    // Per thread: the alias check, the row, the page and the reply drafts
    // other inboxes hold. Once for the page: the owner's inboxes and the
    // eight lookups by message id.
    assert_eq!(repo.total_calls(), 50 * 4 + 1 + 8);
    assert!(
        repo.most_in_flight() <= 4,
        "{} repository calls ran at once",
        repo.most_in_flight()
    );
    Ok(())
}
