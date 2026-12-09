use super::*;
use crate::EmailPgRepo;
use chrono::{DateTime, TimeDelta, Utc};
use crm_core::service::NoOpCrmService;
use email_core::draft_reply::{
    AHEAD_DRAFTS_PER_DAY, DraftReplyError, DraftReplyInput, DraftReplyOutcome, DraftReplyRollout,
    DraftReplyService, MacroDraftInsert, MacroDraftOrigin, ReplyRequest, ReplyWriteError,
    ReplyWriter, WRITE_CLAIM_SECONDS, WrittenReply,
};
use email_core::models::{ResolvedDraftInput, UpsertedContacts};
use email_core::ports::{EmailRepo, NoOpEnqueuer};
use email_core::service::EmailServiceImpl;
use email_core::shared_thread_replies::NoSharedThreadReplies;
use entity_access_management_core::models::EntityAccessManagementError;
use entity_access_management_core::ports::EntityAccessManagementService;
use entity_kind::EntityType;
use frecency_core::services::FrecencyQueryServiceImpl;
use frecency_outbound::postgres::FrecencyPgStorage;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_event_broker_core::NoopMacroEventBroker;
use macro_user_id::cowlike::CowLike;
use sqlx::{Pool, Postgres};
use std::sync::{Arc, Mutex};

const LINK: &str = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa";
const OWNER: &str = "macro|owner@example.com";
const OWNER_EMAIL: &str = "owner@example.com";
/// Thread 1: msg1 sent by the owner, msg2 an unsent reply draft to it.
const THREAD_WITH_DRAFT: &str = "11111111-1111-1111-1111-111111111111";
const SENT: &str = "ee000001-0000-0000-0000-000000000001";
const USER_DRAFT: &str = "ee000002-0000-0000-0000-000000000002";
/// Thread 2: msg3 received, no draft.
const THREAD: &str = "22222222-2222-2222-2222-222222222222";
const RECEIVED: &str = "ee000003-0000-0000-0000-000000000003";
const FROM_CONTACT: &str = "c0000001-0000-0000-0000-000000000001";

/// Give the fixture's inbox to the owner these tests act as.
async fn own_fixture_inbox(pool: &Pool<Postgres>) {
    sqlx::query!(
        "UPDATE email_links SET macro_id = $1, email_address = $2 WHERE id = $3",
        OWNER,
        OWNER_EMAIL,
        id(LINK),
    )
    .execute(pool)
    .await
    .unwrap();
}

fn id(value: &str) -> Uuid {
    Uuid::parse_str(value).unwrap()
}

fn user(value: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(value).unwrap().into_owned()
}

fn reply_to(replying_to: &str, thread: &str) -> ResolvedDraftInput {
    ResolvedDraftInput {
        draft_generation: 0,
        db_id: Uuid::now_v7(),
        provider_id: None,
        replying_to_id: Some(id(replying_to)),
        provider_thread_id: None,
        thread_db_id: id(thread),
        subject: "Re: Different thread".to_owned(),
        from_name: None,
        to: vec![],
        cc: vec![],
        bcc: vec![],
        body_text: Some("Sounds good.".to_owned()),
        body_html: Some("<p>Sounds good.</p>".to_owned()),
        body_macro: None,
        headers_json: Some(serde_json::json!([{ "Macro-In-Reply-To": replying_to }])),
        send_time: None,
        actor_id: Some(OWNER.to_owned()),
        draft_client_id: None,
        thread_client_id: None,
    }
}

fn origin(replying_to: &str) -> MacroDraftOrigin {
    origin_by(replying_to, DraftReplyTrigger::Ahead)
}

fn origin_by(replying_to: &str, trigger: DraftReplyTrigger) -> MacroDraftOrigin {
    MacroDraftOrigin {
        replying_to_id: id(replying_to),
        user_id: OWNER.to_owned(),
        trigger,
        model: "google/gemini-4-hydrogen".to_owned(),
    }
}

/// The owner as a Macro user, whom writes and settings belong to.
async fn create_owner(pool: &Pool<Postgres>) {
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id)
         VALUES ('00000000-0000-4000-8000-000000006884', 'owner@example.com', 'owner@example.com', 'draft-reply-owner')"
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id)
           VALUES ($1, 'owner@example.com', '00000000-0000-4000-8000-000000006884')"#,
        OWNER
    )
    .execute(pool)
    .await
    .unwrap();
}

fn claim(replying_to: Uuid, trigger: DraftReplyTrigger, now: DateTime<Utc>) -> WriteClaim {
    WriteClaim {
        link_id: id(LINK),
        replying_to_id: replying_to,
        trigger,
        now,
    }
}

fn contacts() -> UpsertedContacts {
    UpsertedContacts {
        from_contact_id: Some(id(FROM_CONTACT)),
        recipients: vec![],
    }
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_draft"))
)]
async fn a_thread_is_read_only_from_its_owners_own_inbox(pool: Pool<Postgres>) {
    own_fixture_inbox(&pool).await;
    let store = DraftReplyPg::new(pool);

    let thread = store
        .owned_thread(&user(OWNER), id(THREAD_WITH_DRAFT))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(thread.link_id, id(LINK));
    assert_eq!(thread.owner_email, OWNER_EMAIL);
    assert!(thread.has_unsent_draft);
    let ids: Vec<Uuid> = thread.messages.iter().map(|m| m.id).collect();
    assert_eq!(ids, [id(SENT)], "drafts are not messages to answer");
    assert!(thread.messages[0].from_owner);
    assert_eq!(thread.messages[0].to[0].email, "bob@example.com");
    assert!(
        store
            .owned_thread(&user("macro|someone@example.com"), id(THREAD_WITH_DRAFT))
            .await
            .unwrap()
            .is_none()
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_draft"))
)]
async fn settings_default_to_the_free_model_and_round_trip(pool: Pool<Postgres>) {
    create_owner(&pool).await;
    let store = DraftReplyPg::new(pool);
    assert_eq!(
        store.settings(&user(OWNER)).await.unwrap(),
        DraftReplySettings::default()
    );

    let settings = DraftReplySettings {
        click_model: Some(
            DraftModelId::try_from("anthropic/claude-sonnet-5-5".to_owned()).unwrap(),
        ),
        ahead_enabled: true,
        ahead_model: None,
    };
    store.save_settings(&user(OWNER), &settings).await.unwrap();
    store.save_settings(&user(OWNER), &settings).await.unwrap();

    assert_eq!(store.settings(&user(OWNER)).await.unwrap(), settings);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_draft"))
)]
async fn a_macro_reply_draft_is_written_once_and_never_over_a_users_draft(pool: Pool<Postgres>) {
    own_fixture_inbox(&pool).await;
    create_owner(&pool).await;
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let store = DraftReplyPg::new(pool);

    let over_user_draft = repo
        .insert_macro_reply_draft(
            &reply_to(SENT, THREAD_WITH_DRAFT),
            &contacts(),
            id(LINK),
            None,
            &origin(SENT),
        )
        .await
        .unwrap();
    assert_eq!(over_user_draft, MacroDraftInsert::Existing(id(USER_DRAFT)));

    let first = repo
        .insert_macro_reply_draft(
            &reply_to(RECEIVED, THREAD),
            &contacts(),
            id(LINK),
            None,
            &origin(RECEIVED),
        )
        .await
        .unwrap();
    let MacroDraftInsert::Inserted(settled) = first else {
        panic!("expected an insert, got {first:?}");
    };
    let again = repo
        .insert_macro_reply_draft(
            &reply_to(RECEIVED, THREAD),
            &contacts(),
            id(LINK),
            None,
            &origin(RECEIVED),
        )
        .await
        .unwrap();
    assert_eq!(again, MacroDraftInsert::Existing(settled.message_db_id));

    assert_eq!(
        store
            .claim_write(
                &user(OWNER),
                claim(id(RECEIVED), DraftReplyTrigger::Click, Utc::now())
            )
            .await
            .unwrap(),
        ClaimedWrite::Existing(Some(settled.message_db_id))
    );
    let origins = store.origins(&user(OWNER), id(THREAD)).await.unwrap();
    assert_eq!(
        origins,
        [DraftReplyOrigin {
            draft_id: settled.message_db_id,
            trigger: DraftReplyTrigger::Ahead,
        }]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_draft"))
)]
async fn a_discarded_macro_draft_frees_its_message_for_the_next_one(pool: Pool<Postgres>) {
    own_fixture_inbox(&pool).await;
    create_owner(&pool).await;
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );
    let store = DraftReplyPg::new(pool.clone());
    let MacroDraftInsert::Inserted(discarded) = repo
        .insert_macro_reply_draft(
            &reply_to(RECEIVED, THREAD),
            &contacts(),
            id(LINK),
            None,
            &origin_by(RECEIVED, DraftReplyTrigger::Click),
        )
        .await
        .unwrap()
    else {
        panic!("expected an insert");
    };
    // Discarded in the provider's own app: the row stays as a tombstone.
    sqlx::query!(
        r#"UPDATE email_messages
           SET mailbox_state = COALESCE(mailbox_state, '{}'::jsonb) || '{"provider_missing": true}'
           WHERE id = $1"#,
        discarded.message_db_id,
    )
    .execute(&pool)
    .await
    .unwrap();

    let claimed = store
        .claim_write(
            &user(OWNER),
            claim(id(RECEIVED), DraftReplyTrigger::Click, Utc::now()),
        )
        .await
        .unwrap();
    assert!(matches!(claimed, ClaimedWrite::Claimed(_)), "{claimed:?}");
    let next = repo
        .insert_macro_reply_draft(
            &reply_to(RECEIVED, THREAD),
            &contacts(),
            id(LINK),
            None,
            &origin_by(RECEIVED, DraftReplyTrigger::Click),
        )
        .await
        .unwrap();
    let MacroDraftInsert::Inserted(saved) = next else {
        panic!("expected a new draft, got {next:?}");
    };
    let origins = store.origins(&user(OWNER), id(THREAD)).await.unwrap();
    assert_eq!(
        origins.iter().map(|o| o.draft_id).collect::<Vec<_>>(),
        [saved.message_db_id]
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_draft"))
)]
async fn a_running_write_holds_its_message_until_it_finishes_or_lapses(pool: Pool<Postgres>) {
    own_fixture_inbox(&pool).await;
    create_owner(&pool).await;
    let store = DraftReplyPg::new(pool);
    let now = Utc::now();
    let owner = user(OWNER);

    let ClaimedWrite::Claimed(first) = store
        .claim_write(&owner, claim(id(RECEIVED), DraftReplyTrigger::Click, now))
        .await
        .unwrap()
    else {
        panic!("expected a claim");
    };
    assert_eq!(
        store
            .claim_write(&owner, claim(id(RECEIVED), DraftReplyTrigger::Ahead, now))
            .await
            .unwrap(),
        ClaimedWrite::Existing(None)
    );

    store.finish_write(first).await.unwrap();
    assert!(matches!(
        store
            .claim_write(&owner, claim(id(RECEIVED), DraftReplyTrigger::Click, now))
            .await
            .unwrap(),
        ClaimedWrite::Claimed(_)
    ));
    // That write never finishes: its claim lapses.
    let lapsed = now + TimeDelta::seconds(WRITE_CLAIM_SECONDS + 1);
    assert!(matches!(
        store
            .claim_write(
                &owner,
                claim(id(RECEIVED), DraftReplyTrigger::Click, lapsed)
            )
            .await
            .unwrap(),
        ClaimedWrite::Claimed(_)
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_draft"))
)]
async fn the_daily_cap_counts_ahead_writes_even_after_their_drafts_go(pool: Pool<Postgres>) {
    own_fixture_inbox(&pool).await;
    create_owner(&pool).await;
    let store = DraftReplyPg::new(pool.clone());
    let owner = user(OWNER);
    let now = Utc::now();

    for _ in 0..AHEAD_DRAFTS_PER_DAY {
        let ClaimedWrite::Claimed(write) = store
            .claim_write(&owner, claim(Uuid::now_v7(), DraftReplyTrigger::Ahead, now))
            .await
            .unwrap()
        else {
            panic!("under the cap");
        };
        store.finish_write(write).await.unwrap();
    }
    // Gmail discards hard-delete drafts and their origins with them.
    sqlx::query!("DELETE FROM email_draft_reply_origins")
        .execute(&pool)
        .await
        .unwrap();

    assert_eq!(
        store
            .claim_write(&owner, claim(id(RECEIVED), DraftReplyTrigger::Ahead, now))
            .await
            .unwrap(),
        ClaimedWrite::DailyCap
    );
    assert!(matches!(
        store
            .claim_write(&owner, claim(id(RECEIVED), DraftReplyTrigger::Click, now))
            .await
            .unwrap(),
        ClaimedWrite::Claimed(_)
    ));
    let tomorrow = now + TimeDelta::days(1) + TimeDelta::seconds(1);
    assert!(matches!(
        store
            .claim_write(
                &owner,
                claim(Uuid::now_v7(), DraftReplyTrigger::Ahead, tomorrow)
            )
            .await
            .unwrap(),
        ClaimedWrite::Claimed(_)
    ));
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_draft"))
)]
async fn an_ahead_draft_is_not_saved_beside_the_persons_draft_in_the_thread(pool: Pool<Postgres>) {
    own_fixture_inbox(&pool).await;
    // The person's draft in the thread no longer answers the sent message
    // (a forward, say).
    sqlx::query!(
        "UPDATE email_messages SET replying_to_id = NULL, headers_jsonb = '[]'::jsonb WHERE id = $1",
        id(USER_DRAFT),
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = EmailPgRepo::new(
        pool.clone(),
        std::sync::Arc::new(entity_access_outbound::PgAccessRepository::new(
            pool.clone(),
        )),
    );

    let ahead = repo
        .insert_macro_reply_draft(
            &reply_to(SENT, THREAD_WITH_DRAFT),
            &contacts(),
            id(LINK),
            None,
            &origin_by(SENT, DraftReplyTrigger::Ahead),
        )
        .await
        .unwrap();
    assert_eq!(ahead, MacroDraftInsert::ThreadHasDraft);

    let click = repo
        .insert_macro_reply_draft(
            &reply_to(SENT, THREAD_WITH_DRAFT),
            &contacts(),
            id(LINK),
            None,
            &origin_by(SENT, DraftReplyTrigger::Click),
        )
        .await
        .unwrap();
    assert!(matches!(click, MacroDraftInsert::Inserted(_)), "{click:?}");
}

#[derive(Clone)]
struct RecordingWriter(Arc<Mutex<Vec<(String, ReplyRequest)>>>);

impl RecordingWriter {
    fn new() -> Self {
        Self(Arc::new(Mutex::new(Vec::new())))
    }
}

impl ReplyWriter for RecordingWriter {
    async fn write(
        &self,
        owner: &MacroUserIdStr<'static>,
        request: &ReplyRequest,
    ) -> Result<WrittenReply, ReplyWriteError> {
        self.0
            .lock()
            .unwrap()
            .push((owner.as_ref().to_owned(), request.clone()));
        Ok(WrittenReply {
            text: if request.input.current_draft.is_some() {
                "Shortened reply.".to_owned()
            } else {
                "Sounds good, see you then.".to_owned()
            },
            model: request
                .model
                .as_ref()
                .map_or("google/gemini-4-hydrogen", DraftModelId::as_str)
                .to_owned(),
        })
    }
}

#[derive(Clone)]
struct UnusedProjectAccess;

impl EntityAccessManagementService for UnusedProjectAccess {
    async fn add_entity_to_project(
        &self,
        _: &Uuid,
        _: EntityType,
        _: &Uuid,
    ) -> Result<(), EntityAccessManagementError> {
        unreachable!()
    }

    async fn remove_entity_from_project(
        &self,
        _: &Uuid,
        _: EntityType,
        _: &Uuid,
    ) -> Result<(), EntityAccessManagementError> {
        unreachable!()
    }

    async fn move_project(
        &self,
        _: &Uuid,
        _: Option<&Uuid>,
        _: Option<&Uuid>,
    ) -> Result<(), EntityAccessManagementError> {
        unreachable!()
    }
}

struct AlwaysEnabled;

impl DraftReplyRollout for AlwaysEnabled {
    async fn enabled(&self, _: &MacroUserIdStr<'_>) -> bool {
        true
    }
}

async fn insert_user(pool: &Pool<Postgres>, macro_user_uuid: &str, macro_id: &str, email: &str) {
    let uid = id(macro_user_uuid);
    let stripe_id = format!("draft-reply-test-{macro_user_uuid}");
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id)
         VALUES ($1, $2, $3, $4)",
        uid,
        email,
        email,
        stripe_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ($1, $2, $3)"#,
        macro_id,
        email,
        uid,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn email_service(
    pool: Pool<Postgres>,
) -> Arc<
    EmailServiceImpl<
        EmailPgRepo,
        FrecencyQueryServiceImpl<FrecencyPgStorage>,
        NoOpEnqueuer,
        NoOpCrmService,
        UnusedProjectAccess,
    >,
> {
    Arc::new(EmailServiceImpl::from(
        email_core::service::EmailServiceParts {
            sender_provider: Arc::new(email_core::senders::UnavailableEmailSenderProvider),
            shared_thread_replies: Arc::new(NoSharedThreadReplies),
            email_repo: EmailPgRepo::new(
                pool.clone(),
                Arc::new(entity_access_outbound::PgAccessRepository::new(
                    pool.clone(),
                )),
            ),
            frecency_service: FrecencyQueryServiceImpl::new(FrecencyPgStorage::new(pool)),
            enqueuer: NoOpEnqueuer,
            crm_service: NoOpCrmService,
            entity_access_management_service: UnusedProjectAccess,
            macro_event_broker: NoopMacroEventBroker,
            sent_undo_delay_secs: 5,
        },
    ))
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_draft"))
)]
async fn click_and_rewrite_succeed_on_an_additional_inbox_and_refuse_others(pool: Pool<Postgres>) {
    own_fixture_inbox(&pool).await;
    create_owner(&pool).await;

    let primary = "macro|primary@example.com";
    let other_primary = "macro|other-primary@example.com";
    let stranger = "macro|stranger@example.com";
    insert_user(
        &pool,
        "00000000-0000-4000-8000-000000006885",
        primary,
        "primary@example.com",
    )
    .await;
    insert_user(
        &pool,
        "00000000-0000-4000-8000-000000006886",
        other_primary,
        "other-primary@example.com",
    )
    .await;
    insert_user(
        &pool,
        "00000000-0000-4000-8000-000000006887",
        stranger,
        "stranger@example.com",
    )
    .await;

    // Attach the fixture Gmail inbox (OWNER) to PRIMARY as an additional inbox.
    sqlx::query!(
        "INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
         VALUES ($1, $2, $3)",
        primary,
        OWNER,
        id(LINK),
    )
    .execute(&pool)
    .await
    .unwrap();

    // Create a second additional inbox (Outlook) attached to PRIMARY, to verify
    // mailbox draft snapshots and FOR SHARE authorization on an additional inbox.
    let outlook_link = id("77777777-7777-4000-8000-000000000001");
    let outlook_thread = id("77777777-7777-4000-8000-000000000002");
    let outlook_msg = id("77777777-7777-4000-8000-000000000003");
    let outlook_contact = id("77777777-7777-4000-8000-000000000004");
    sqlx::query!(
        "INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active, created_at, updated_at)
         VALUES ($1, $2, 'fa-outlook-extra', 'extra-outlook@example.com', 'OUTLOOK', true, NOW(), NOW())",
        outlook_link,
        OWNER,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
         VALUES ($1, $2, $3)",
        primary,
        OWNER,
        outlook_link,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO email_contacts (id, link_id, email_address, name, created_at, updated_at)
         VALUES ($1, $2, 'sender@example.com', 'Sender', NOW(), NOW())",
        outlook_contact,
        outlook_link,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO email_threads (id, provider_id, link_id, inbox_visible, is_read, created_at, updated_at)
         VALUES ($1, 'provider-outlook-thread', $2, true, false, NOW(), NOW())",
        outlook_thread,
        outlook_link,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO email_messages (id, provider_id, thread_id, provider_thread_id, link_id, from_contact_id, subject, snippet, body_text, is_read, is_sent, is_draft, has_attachments, internal_date_ts, created_at, updated_at)
         VALUES ($1, 'provider-outlook-msg', $2, 'provider-outlook-thread', $3, $4, 'Outlook invite', 'Can you join?', 'Can you join tomorrow?', false, false, false, false, NOW(), NOW(), NOW())",
        outlook_msg,
        outlook_thread,
        outlook_link,
        outlook_contact,
    )
    .execute(&pool)
    .await
    .unwrap();

    // Create a third additional inbox attached to OTHER_PRIMARY (not PRIMARY),
    // and share its thread with PRIMARY to ensure shares stay refused.
    let other_link = id("88888888-8888-4000-8000-000000000001");
    let other_thread = id("88888888-8888-4000-8000-000000000002");
    sqlx::query!(
        "INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active, created_at, updated_at)
         VALUES ($1, $2, 'fa-other-extra', 'other-extra@example.com', 'GMAIL', true, NOW(), NOW())",
        other_link,
        OWNER,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO macro_user_links (primary_macro_id, child_macro_id, link_id)
         VALUES ($1, $2, $3)",
        other_primary,
        OWNER,
        other_link,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO email_threads (id, provider_id, link_id, inbox_visible, is_read, created_at, updated_at)
         VALUES ($1, 'provider-other-thread', $2, true, false, NOW(), NOW())",
        other_thread,
        other_link,
    )
    .execute(&pool)
    .await
    .unwrap();

    // Share THREAD with STRANGER at edit access, and share other_thread with PRIMARY.
    sqlx::query!(
        "INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
         VALUES ($1, 'email_thread', $2, 'user', 'edit'),
                ($3, 'email_thread', $4, 'user', 'edit')",
        id(THREAD),
        stranger,
        other_thread,
        primary,
    )
    .execute(&pool)
    .await
    .unwrap();

    let store = DraftReplyPg::new(pool.clone());
    let writer = RecordingWriter::new();
    let saver = email_service(pool.clone());
    let service = DraftReplyService::new(store.clone(), writer.clone(), saver, AlwaysEnabled);

    // PRIMARY configures a custom click model; OWNER stays on the default.
    let chosen_model = DraftModelId::try_from("anthropic/claude-sonnet-5-5".to_owned()).unwrap();
    store
        .save_settings(
            &user(primary),
            &DraftReplySettings {
                click_model: Some(chosen_model.clone()),
                ahead_enabled: false,
                ahead_model: None,
            },
        )
        .await
        .unwrap();

    // 1. Click on Gmail additional inbox succeeds: uses PRIMARY's settings/identity
    // and saves the draft into the additional inbox's thread.
    let clicked = service
        .draft(
            user(primary),
            id(THREAD),
            DraftReplyTrigger::Click,
            Utc::now(),
            DraftReplyInput {
                instruction: Some("respond hey".to_owned()),
                current_draft: None,
            },
        )
        .await
        .unwrap();
    let DraftReplyOutcome::Created(saved) = clicked else {
        panic!("expected Created, got {clicked:?}");
    };
    assert_eq!(saved.thread_id, id(THREAD));

    let saved_row = sqlx::query!(
        "SELECT m.link_id, m.thread_id, m.replying_to_id, m.is_draft, m.is_sent, c.email_address AS from_email
         FROM email_messages m
         JOIN email_contacts c ON c.id = m.from_contact_id
         WHERE m.id = $1",
        saved.draft_id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(saved_row.link_id, id(LINK));
    assert_eq!(saved_row.thread_id, id(THREAD));
    assert_eq!(saved_row.replying_to_id, Some(id(RECEIVED)));
    assert!(saved_row.is_draft);
    assert!(!saved_row.is_sent);
    assert_eq!(saved_row.from_email, OWNER_EMAIL);

    let origins = store.origins(&user(primary), id(THREAD)).await.unwrap();
    assert_eq!(
        origins,
        [DraftReplyOrigin {
            draft_id: saved.draft_id,
            trigger: DraftReplyTrigger::Click,
        }]
    );

    let write_row = sqlx::query!(
        "SELECT user_id, finished_at FROM email_draft_reply_writes WHERE replying_to_id = $1",
        id(RECEIVED),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(write_row.user_id, primary);
    assert!(write_row.finished_at.is_some());

    // 2. Rewrite on Gmail additional inbox succeeds as PRIMARY with PRIMARY's model.
    let rewritten = service
        .draft(
            user(primary),
            id(THREAD),
            DraftReplyTrigger::Click,
            Utc::now(),
            DraftReplyInput {
                instruction: Some("make it shorter".to_owned()),
                current_draft: Some("Sounds good, see you then.".to_owned()),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        rewritten,
        DraftReplyOutcome::Rewritten("Shortened reply.".to_owned())
    );

    // 3. Click on Outlook additional inbox succeeds and snapshots the mailbox draft
    // with PRIMARY as the authorized actor.
    let outlook_clicked = service
        .draft(
            user(primary),
            outlook_thread,
            DraftReplyTrigger::Click,
            Utc::now(),
            DraftReplyInput::default(),
        )
        .await
        .unwrap();
    let DraftReplyOutcome::Created(outlook_saved) = outlook_clicked else {
        panic!("expected Created on Outlook additional inbox, got {outlook_clicked:?}");
    };
    let mailbox_draft = sqlx::query!(
        "SELECT link_id, actor_id FROM email_mailbox_drafts WHERE message_id = $1",
        outlook_saved.draft_id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(mailbox_draft.link_id, outlook_link);
    assert_eq!(mailbox_draft.actor_id, primary);

    // Verify the writer was always called as PRIMARY with PRIMARY's click_model.
    {
        let calls = writer.0.lock().unwrap();
        assert_eq!(calls.len(), 3);
        for (actor, request) in calls.iter() {
            assert_eq!(actor, primary);
            assert_eq!(request.model.as_ref(), Some(&chosen_model));
        }
    }

    // 4. Someone else's inbox, a shared thread, and an additional inbox attached
    // to a different primary are all refused with ThreadNotFound for click and rewrite.
    let refused_cases = [
        // Shared thread (STRANGER has edit access on THREAD)
        (stranger, id(THREAD)),
        // Someone else's inbox (STRANGER has no access on THREAD_WITH_DRAFT)
        (stranger, id(THREAD_WITH_DRAFT)),
        // Additional inbox attached to PRIMARY, requested by OTHER_PRIMARY
        (other_primary, id(THREAD)),
        // Additional inbox attached to OTHER_PRIMARY (even though shared with PRIMARY)
        (primary, other_thread),
    ];
    let calls_before = writer.0.lock().unwrap().len();
    for (caller, thread_id) in refused_cases {
        for input in [
            DraftReplyInput::default(),
            DraftReplyInput {
                instruction: Some("shorter".to_owned()),
                current_draft: Some("existing draft".to_owned()),
            },
        ] {
            let err = service
                .draft(
                    user(caller),
                    thread_id,
                    DraftReplyTrigger::Click,
                    Utc::now(),
                    input,
                )
                .await
                .unwrap_err();
            assert!(
                matches!(err, DraftReplyError::ThreadNotFound),
                "expected ThreadNotFound for {caller} on {thread_id}, got {err:?}"
            );
        }
    }
    assert_eq!(writer.0.lock().unwrap().len(), calls_before);

    // 5. Detaching the additional inbox revokes both draft origins and new requests.
    sqlx::query!(
        "DELETE FROM macro_user_links WHERE primary_macro_id = $1 AND link_id = $2",
        primary,
        id(LINK),
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        store
            .origins(&user(primary), id(THREAD))
            .await
            .unwrap()
            .is_empty()
    );
    let detached_err = service
        .draft(
            user(primary),
            id(THREAD),
            DraftReplyTrigger::Click,
            Utc::now(),
            DraftReplyInput::default(),
        )
        .await
        .unwrap_err();
    assert!(matches!(detached_err, DraftReplyError::ThreadNotFound));
}
