use super::*;
use crate::domain::draft_reply::{
    AHEAD_DRAFTS_PER_DAY, MacroDraftInsert, MacroDraftOrigin, WRITE_CLAIM_SECONDS,
};
use crate::domain::models::{ResolvedDraftInput, UpsertedContacts};
use crate::domain::ports::EmailRepo;
use crate::outbound::EmailPgRepo;
use chrono::{DateTime, TimeDelta, Utc};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use sqlx::{Pool, Postgres};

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
    let repo = EmailPgRepo::new(pool.clone());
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
            opened: false,
        }]
    );
    assert!(
        store
            .mark_opened(&user(OWNER), settled.message_db_id)
            .await
            .unwrap()
    );
    assert!(
        !store
            .mark_opened(&user("macro|someone@example.com"), settled.message_db_id)
            .await
            .unwrap()
    );
    assert!(store.origins(&user(OWNER), id(THREAD)).await.unwrap()[0].opened);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("email_draft"))
)]
async fn a_discarded_macro_draft_frees_its_message_for_the_next_one(pool: Pool<Postgres>) {
    own_fixture_inbox(&pool).await;
    create_owner(&pool).await;
    let repo = EmailPgRepo::new(pool.clone());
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
    let repo = EmailPgRepo::new(pool);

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
