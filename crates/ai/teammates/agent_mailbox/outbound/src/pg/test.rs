use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;
use agent_mailbox_core::models::MailboxAddress;
use agent_mailbox_core::ports::MailboxAddresses;

const ADA: &str = "macro|ada-1@agents.macro.invalid";
const DAILY_TWO: SendLimits = SendLimits {
    per_hour: 10,
    per_day: 2,
};
const ONE_A_DAY: SendLimits = SendLimits {
    per_hour: 1,
    per_day: 1,
};

fn ada() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(ADA).unwrap().into_owned()
}

pub(super) async fn insert_user(pool: &PgPool, id: &str, is_agent: bool) {
    let macro_user_id = Uuid::now_v7();
    let email = id.trim_start_matches("macro|");
    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, $2, $2, $3)
        "#,
        macro_user_id,
        email,
        format!("cus_{email}"),
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, name, macro_user_id, "isAgent") VALUES ($1, $2, 'Ada', $3, $4)"#,
        id,
        email,
        macro_user_id,
        is_agent,
    )
    .execute(pool)
    .await
    .unwrap();
    if is_agent {
        let team_id = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Agents', $2)",
            team_id,
            id,
        )
        .execute(pool)
        .await
        .unwrap();
        sqlx::query!(
            "INSERT INTO team_agents (user_id, team_id, persona_seed) VALUES ($1, $2, '{}')",
            id,
            team_id,
        )
        .execute(pool)
        .await
        .unwrap();
    }
}

fn provisioned() -> ProvisionedMailbox {
    ProvisionedMailbox {
        id: ProviderMailboxId("inbox-1".to_owned()),
        address: "ada@example.net".to_owned(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_first_reservation_wins_and_a_create_records_only_on_its_own_row(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);

    let first = repository
        .reserve(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    let second = repository
        .reserve(&ada(), Uuid::from_u128(2))
        .await
        .unwrap();
    let stale = repository
        .record_created(&ada(), Uuid::from_u128(2), &provisioned())
        .await
        .unwrap();
    let recorded = repository
        .record_created(&ada(), Uuid::from_u128(1), &provisioned())
        .await
        .unwrap();

    assert_eq!(first.create_key, Uuid::from_u128(1));
    assert_eq!(second, first);
    assert!(!stale);
    assert!(recorded);
    assert_eq!(
        repository.mailbox(&ada()).await.unwrap().unwrap().provider,
        Some(provisioned())
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_daily_cap_counts_each_key_once_within_24_hours(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    repository
        .reserve(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    let yesterday: DateTime<Utc> = "2026-11-29T09:00:00Z".parse().unwrap();
    let now: DateTime<Utc> = "2026-11-30T10:00:00Z".parse().unwrap();

    let old = repository
        .reserve_send(&ada(), Uuid::from_u128(10), DAILY_TWO, yesterday)
        .await
        .unwrap();
    let first = repository
        .reserve_send(&ada(), Uuid::from_u128(11), DAILY_TWO, now)
        .await
        .unwrap();
    let retry = repository
        .reserve_send(&ada(), Uuid::from_u128(11), DAILY_TWO, now)
        .await
        .unwrap();
    let second = repository
        .reserve_send(&ada(), Uuid::from_u128(12), DAILY_TWO, now)
        .await
        .unwrap();
    let third = repository
        .reserve_send(&ada(), Uuid::from_u128(13), DAILY_TWO, now)
        .await
        .unwrap();
    let expired = repository
        .reserve_send(&ada(), Uuid::from_u128(10), DAILY_TWO, now)
        .await
        .unwrap();

    assert_eq!(old, SendReservation::Proceed);
    assert_eq!(first, SendReservation::Proceed);
    assert_eq!(retry, SendReservation::Proceed);
    assert_eq!(second, SendReservation::Proceed);
    assert_eq!(
        third,
        SendReservation::LimitReached {
            retry_at: "2026-12-01T10:00:00Z".parse().unwrap()
        }
    );
    assert_eq!(
        expired,
        SendReservation::KeyExpired,
        "past the provider's replay window"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_row_is_deleted_only_as_it_was_read_and_takes_its_sends(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    repository
        .reserve(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    let now = Utc::now();
    repository
        .reserve_send(&ada(), Uuid::from_u128(10), ONE_A_DAY, now)
        .await
        .unwrap();
    repository
        .record_created(&ada(), Uuid::from_u128(1), &provisioned())
        .await
        .unwrap();

    // Read before the create was recorded: the row changed, so it stays.
    let stale = repository
        .delete_unchanged(&ada(), Uuid::from_u128(1), None)
        .await
        .unwrap();
    let deleted = repository
        .delete_unchanged(&ada(), Uuid::from_u128(1), Some(&provisioned().id))
        .await
        .unwrap();
    let gone = repository.mailbox(&ada()).await.unwrap();
    repository
        .reserve(&ada(), Uuid::from_u128(2))
        .await
        .unwrap();
    let after = repository
        .reserve_send(&ada(), Uuid::from_u128(11), ONE_A_DAY, now)
        .await
        .unwrap();

    assert!(!stale);
    assert!(deleted);
    assert_eq!(gone, None);
    assert_eq!(after, SendReservation::Proceed);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_row_is_ready_only_once_its_mailbox_is_recorded(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    repository
        .reserve(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();

    let early = repository
        .mark_ready(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    repository
        .record_created(&ada(), Uuid::from_u128(1), &provisioned())
        .await
        .unwrap();
    let ready = repository
        .mark_ready(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();

    assert!(!early);
    assert!(ready);
    assert!(repository.mailbox(&ada()).await.unwrap().unwrap().ready);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_seated_agent_teammates_have_a_name_in_the_directory(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    insert_user(&pool, "macro|person@example.com", false).await;
    insert_user(&pool, "macro|removed@agents.macro.invalid", false).await;
    sqlx::query!(
        r#"UPDATE "User" SET "isAgent" = TRUE WHERE id = 'macro|removed@agents.macro.invalid'"#
    )
    .execute(&pool)
    .await
    .unwrap();
    let directory = PgAgentDirectory::new(pool);

    let agent = directory.agent_name(&ada()).await.unwrap();
    let person = directory
        .agent_name(&MacroUserIdStr::parse_from_str("macro|person@example.com").unwrap())
        .await
        .unwrap();

    let removed = directory
        .agent_name(&MacroUserIdStr::parse_from_str("macro|removed@agents.macro.invalid").unwrap())
        .await
        .unwrap();

    assert_eq!(agent, Some("Ada".to_owned()));
    assert_eq!(person, None);
    assert_eq!(removed, None, "an agent without a seat was removed");
}

async fn ready_mailbox(repository: &PgAgentMailboxRepository) {
    repository
        .reserve(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    repository
        .record_created(&ada(), Uuid::from_u128(1), &provisioned())
        .await
        .unwrap();
    repository
        .mark_ready(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
}

fn received(
    message: &str,
    disposition: agent_mailbox_core::models::Disposition,
) -> agent_mailbox_core::models::ReceivedMail {
    agent_mailbox_core::models::ReceivedMail {
        mailbox: ProviderMailboxId("inbox-1".to_owned()),
        message: agent_mailbox_core::models::ProviderMessageId(message.to_owned()),
        agent: ada(),
        event_id: Uuid::now_v7(),
        received_at: "2026-12-01T10:00:00Z".parse().unwrap(),
        injection_risk: agent_mailbox_core::models::InjectionRisk::Medium,
        disposition,
        expected_from_domain: None,
        traceparent: Some(format!("00-{}-{}-01", "1".repeat(32), "2".repeat(16))),
        published: false,
    }
}

fn indexed(message: &str, at: &str) -> agent_mailbox_core::models::IndexedMessage {
    agent_mailbox_core::models::IndexedMessage {
        message_id: agent_mailbox_core::models::ProviderMessageId(message.to_owned()),
        thread_id: Some("thread-1".to_owned()),
        direction: agent_mailbox_core::models::MessageDirection::Inbound,
        from: "grace@example.com".to_owned(),
        to: vec!["ada@example.net".to_owned()],
        cc: vec!["bob@example.com".to_owned()],
        subject: format!("About {message}"),
        preview: "First line".to_owned(),
        text_body: Some("First line\nSecond line".to_owned()),
        at: at.parse().unwrap(),
        injection_risk: agent_mailbox_core::models::InjectionRisk::Medium,
        send_state: None,
        send_at: None,
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_delivery_finds_only_a_ready_mailbox_by_its_provider_id(pool: PgPool) {
    use agent_mailbox_core::ports::ArrivalOutbox;
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    repository
        .reserve(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    repository
        .record_created(&ada(), Uuid::from_u128(1), &provisioned())
        .await
        .unwrap();

    let before_ready = repository
        .mailbox_by_provider(&provisioned().id)
        .await
        .unwrap();
    repository
        .mark_ready(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    let ready = repository
        .mailbox_by_provider(&provisioned().id)
        .await
        .unwrap();
    let other = repository
        .mailbox_by_provider(&ProviderMailboxId("inbox-2".to_owned()))
        .await
        .unwrap();

    assert_eq!(before_ready, None);
    assert_eq!(ready.map(|mailbox| mailbox.agent), Some(ada()));
    assert_eq!(other, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn received_mail_is_recorded_once_and_only_wakes_are_relayed(pool: PgPool) {
    use agent_mailbox_core::models::Disposition;
    use agent_mailbox_core::ports::ArrivalOutbox;
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    ready_mailbox(&repository).await;
    let wake = received("msg-1", Disposition::Wake);

    let first = repository
        .record_received(&wake, &indexed("msg-1", "2026-12-01T10:00:00Z"))
        .await
        .unwrap();
    let repeat = repository
        .record_received(
            &received("msg-1", Disposition::Wake),
            &indexed("msg-1", "2026-12-01T10:00:00Z"),
        )
        .await
        .unwrap();
    repository
        .record_received(
            &received("msg-2", Disposition::Automated),
            &indexed("msg-2", "2026-12-01T10:00:00Z"),
        )
        .await
        .unwrap();
    let claimed = repository
        .claim_due(10, Duration::minutes(1))
        .await
        .unwrap();
    let held = repository
        .claim_due(10, Duration::minutes(1))
        .await
        .unwrap();

    assert!(first);
    assert!(!repeat);
    assert_eq!(claimed, vec![wake], "the stored row reads back whole");
    assert!(held.is_empty(), "a claimed row is held for the lease");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_relayed_row_is_done_and_a_deferred_one_waits(pool: PgPool) {
    use agent_mailbox_core::models::Disposition;
    use agent_mailbox_core::ports::ArrivalOutbox;
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool.clone());
    ready_mailbox(&repository).await;
    let relayed = received("msg-1", Disposition::Wake);
    let deferred = received("msg-2", Disposition::Wake);
    repository
        .record_received(&relayed, &indexed("msg-1", "2026-12-01T10:00:00Z"))
        .await
        .unwrap();
    repository
        .record_received(&deferred, &indexed("msg-2", "2026-12-01T10:00:00Z"))
        .await
        .unwrap();

    let claimed = repository.claim_due(10, Duration::zero()).await.unwrap();
    repository.mark_relayed(&relayed).await.unwrap();
    repository.defer(&deferred).await.unwrap();
    let after = repository.claim_due(10, Duration::zero()).await.unwrap();
    let attempts = sqlx::query_scalar!(
        "SELECT attempts FROM agent_mailbox_messages WHERE message_id = 'msg-2'"
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(claimed.len(), 2);
    assert!(
        after.is_empty(),
        "relayed is done; deferred waits for its retry"
    );
    assert_eq!(attempts, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_released_mailbox_takes_its_mail(pool: PgPool) {
    use agent_mailbox_core::models::Disposition;
    use agent_mailbox_core::ports::ArrivalOutbox;
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool.clone());
    ready_mailbox(&repository).await;
    repository
        .record_received(
            &received("msg-1", Disposition::Wake),
            &indexed("msg-1", "2026-12-01T10:00:00Z"),
        )
        .await
        .unwrap();

    repository
        .delete_unchanged(&ada(), Uuid::from_u128(1), Some(&provisioned().id))
        .await
        .unwrap();
    let left = sqlx::query_scalar!(r#"SELECT count(*) AS "count!" FROM agent_mailbox_messages"#)
        .fetch_one(&pool)
        .await
        .unwrap();

    assert_eq!(left, 0);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_index_lists_newest_first_in_pages_and_opens_one_with_its_body(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    ready_mailbox(&repository).await;
    for (message, at) in [
        ("msg-a", "2026-12-01T09:00:00Z"),
        ("msg-c", "2026-12-01T10:00:00Z"),
        ("msg-b", "2026-12-01T10:00:00Z"),
    ] {
        repository
            .index_message(&ada(), &provisioned().id, &indexed(message, at), None)
            .await
            .unwrap();
    }

    let first = repository.indexed_messages(&ada(), None, 2).await.unwrap();
    let cursor = agent_mailbox_core::models::IndexCursor {
        at: first[1].at,
        message_id: first[1].message_id.clone(),
    };
    let second = repository
        .indexed_messages(&ada(), Some(&cursor), 2)
        .await
        .unwrap();
    let opened = repository
        .indexed_message(
            &ada(),
            &agent_mailbox_core::models::ProviderMessageId("msg-b".to_owned()),
        )
        .await
        .unwrap();

    let ids = |messages: &[agent_mailbox_core::models::IndexedMessage]| {
        messages
            .iter()
            .map(|message| message.message_id.0.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&first), vec!["msg-c", "msg-b"]);
    assert_eq!(ids(&second), vec!["msg-a"]);
    assert_eq!(
        first[1],
        agent_mailbox_core::models::IndexedMessage {
            text_body: None,
            ..indexed("msg-b", "2026-12-01T10:00:00Z")
        },
        "a list leaves bodies out"
    );
    assert_eq!(opened, Some(indexed("msg-b", "2026-12-01T10:00:00Z")));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn mail_a_walk_indexed_first_still_wakes_once_and_a_walk_never_undoes_it(pool: PgPool) {
    use agent_mailbox_core::models::Disposition;
    use agent_mailbox_core::ports::ArrivalOutbox;
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    ready_mailbox(&repository).await;
    let wake = received("msg-1", Disposition::Wake);

    repository
        .index_message(
            &ada(),
            &provisioned().id,
            &indexed("msg-1", "2026-12-01T10:00:00Z"),
            None,
        )
        .await
        .unwrap();
    let nothing_due = repository.claim_due(10, Duration::zero()).await.unwrap();
    let recorded = repository
        .record_received(&wake, &indexed("msg-1", "2026-12-01T10:00:00Z"))
        .await
        .unwrap();
    let repeat = repository
        .record_received(&wake, &indexed("msg-1", "2026-12-01T10:00:00Z"))
        .await
        .unwrap();
    repository
        .index_message(
            &ada(),
            &provisioned().id,
            &indexed("msg-1", "2026-12-01T10:00:00Z"),
            None,
        )
        .await
        .unwrap();
    let claimed = repository.claim_due(10, Duration::zero()).await.unwrap();

    assert!(nothing_due.is_empty(), "a walked message never wakes");
    assert!(recorded, "the webhook's delivery still records the wake");
    assert!(!repeat);
    assert_eq!(claimed, vec![wake]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_agent_catches_up_on_only_the_mail_that_woke_it_from_its_cursor(pool: PgPool) {
    use agent_mailbox_core::models::Disposition;
    use agent_mailbox_core::ports::ArrivalOutbox;
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    ready_mailbox(&repository).await;
    // Automated mail only its expectation let wake the agent names it.
    let mut first = received("msg-1", Disposition::Wake);
    first.event_id = Uuid::from_u128(1);
    first.expected_from_domain =
        Some(agent_mailbox_core::expectations::ExpectedDomain::parse("example.com").unwrap());
    let mut screened = received("msg-2", Disposition::Automated);
    screened.event_id = Uuid::from_u128(2);
    // High-risk mail reaches the agent too, which tells its owner.
    let mut second = received("msg-3", Disposition::HighRisk);
    second.event_id = Uuid::from_u128(3);
    for mail in [&second, &screened, &first] {
        repository
            .record_received(mail, &indexed(&mail.message.0, "2026-12-01T10:00:00Z"))
            .await
            .unwrap();
    }

    let all = repository.wake_arrivals(&ada(), None, 50).await.unwrap();
    let after_first = repository
        .wake_arrivals(&ada(), Some(Uuid::from_u128(1)), 50)
        .await
        .unwrap();
    let mut claimed = repository.claim_due(10, Duration::zero()).await.unwrap();
    claimed.sort_by(|left, right| left.message.0.cmp(&right.message.0));

    let ids = |arrivals: &[agent_mailbox_core::models::WakeArrival]| {
        arrivals
            .iter()
            .map(|arrival| arrival.message_id.0.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ids(&all),
        vec!["msg-1", "msg-3"],
        "oldest first, automated mail left out"
    );
    assert_eq!(ids(&after_first), vec!["msg-3"]);
    assert_eq!(
        all.iter()
            .map(|arrival| arrival
                .expected_from_domain
                .as_ref()
                .map(|domain| domain.as_str()))
            .collect::<Vec<_>>(),
        vec![Some("example.com"), None]
    );
    assert_eq!(
        claimed,
        vec![first, second],
        "the relay reads it back as recorded"
    );
    assert_eq!(
        all[0].injection_risk,
        agent_mailbox_core::models::InjectionRisk::Medium
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_send_waits_until_both_the_hourly_and_the_daily_cap_fit(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    repository
        .reserve(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    let limits = SendLimits {
        per_hour: 2,
        per_day: 3,
    };
    let at = |time: &str| time.parse::<DateTime<Utc>>().unwrap();

    let first = repository
        .reserve_send(
            &ada(),
            Uuid::from_u128(10),
            limits,
            at("2026-12-01T09:00:00Z"),
        )
        .await
        .unwrap();
    let second = repository
        .reserve_send(
            &ada(),
            Uuid::from_u128(11),
            limits,
            at("2026-12-01T09:30:00Z"),
        )
        .await
        .unwrap();
    let hour_full = repository
        .reserve_send(
            &ada(),
            Uuid::from_u128(12),
            limits,
            at("2026-12-01T09:45:00Z"),
        )
        .await
        .unwrap();
    let third = repository
        .reserve_send(
            &ada(),
            Uuid::from_u128(12),
            limits,
            at("2026-12-01T10:10:00Z"),
        )
        .await
        .unwrap();
    let both_full = repository
        .reserve_send(
            &ada(),
            Uuid::from_u128(13),
            limits,
            at("2026-12-01T10:20:00Z"),
        )
        .await
        .unwrap();
    let caps = repository
        .send_caps(&ada(), limits, 100, at("2026-12-01T10:20:00Z"))
        .await
        .unwrap();

    assert_eq!(first, SendReservation::Proceed);
    assert_eq!(second, SendReservation::Proceed);
    assert_eq!(
        hour_full,
        SendReservation::LimitReached {
            retry_at: at("2026-12-01T10:00:00Z")
        },
        "the hour frees one when its oldest send leaves it"
    );
    assert_eq!(third, SendReservation::Proceed);
    assert_eq!(
        both_full,
        SendReservation::LimitReached {
            retry_at: at("2026-12-02T09:00:00Z")
        },
        "the hour fits at 10:30, the day not until its oldest send leaves it"
    );
    assert_eq!(
        caps,
        SendCaps {
            hour: CapUse {
                used: 2,
                limit: 2,
                resets_at: Some(at("2026-12-01T10:30:00Z")),
            },
            day: CapUse {
                used: 3,
                limit: 3,
                resets_at: Some(at("2026-12-02T09:00:00Z")),
            },
            queued: QueueUse {
                count: 0,
                limit: 100,
            },
        }
    );
}

fn queue_entry(send_key: u128, send_at: &str) -> QueueEntry {
    let send_key = Uuid::from_u128(send_key);
    QueueEntry {
        message: IndexedMessage {
            message_id: QueueEntry::queued_id(send_key),
            thread_id: None,
            direction: MessageDirection::Outbound,
            from: "ada@example.net".to_owned(),
            to: vec!["grace@example.com".to_owned()],
            cc: vec!["bob@example.com".to_owned()],
            subject: "Hello".to_owned(),
            preview: "Body".to_owned(),
            text_body: Some("Body".to_owned()),
            at: "2026-12-01T09:00:00Z".parse().unwrap(),
            injection_risk: agent_mailbox_core::models::InjectionRisk::None,
            send_state: Some(SendState::Queued),
            send_at: Some(send_at.parse().unwrap()),
        },
        send_key,
        reply_to: None,
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_queued_send_is_one_row_per_key_and_the_queue_is_capped(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    ready_mailbox(&repository).await;
    let first = queue_entry(1, "2026-12-01T10:00:00Z");

    let queued = repository
        .queue_send(&ada(), &provisioned().id, &first, 2)
        .await
        .unwrap();
    let retried = repository
        .queue_send(&ada(), &provisioned().id, &first, 2)
        .await
        .unwrap();
    let found = repository
        .send_by_key(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    repository
        .queue_send(
            &ada(),
            &provisioned().id,
            &queue_entry(2, "2026-12-01T10:00:00Z"),
            2,
        )
        .await
        .unwrap();
    let full = repository
        .queue_send(
            &ada(),
            &provisioned().id,
            &queue_entry(3, "2026-12-01T10:00:00Z"),
            2,
        )
        .await
        .unwrap();
    let listed = repository.indexed_messages(&ada(), None, 10).await.unwrap();

    let expected = SendRecord::Outcome(SendOutcome::Queued(QueuedSend {
        id: QueueEntry::queued_id(Uuid::from_u128(1)),
        send_at: "2026-12-01T10:00:00Z".parse().unwrap(),
    }));
    assert_eq!(queued, Some(expected.clone()));
    assert_eq!(retried, Some(expected.clone()));
    assert_eq!(found, Some(expected));
    assert_eq!(full, None, "a third queued send is past the cap of two");
    assert_eq!(listed.len(), 2);
    // Queued at the same time: newest id first.
    assert_eq!(
        listed[1],
        IndexedMessage {
            text_body: None,
            ..first.message
        },
        "a list shows a queued send with its state and time"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_due_send_is_claimed_once_for_its_lease_then_takes_the_providers_id(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool.clone());
    ready_mailbox(&repository).await;
    let due = queue_entry(1, "2026-12-01T10:00:00Z");
    let later = queue_entry(2, "2999-01-01T00:00:00Z");
    let mut reply = queue_entry(3, "2026-12-01T10:00:00Z");
    reply.reply_to = Some(ProviderMessageId("msg-1".to_owned()));
    for entry in [&due, &later, &reply] {
        repository
            .queue_send(&ada(), &provisioned().id, entry, 100)
            .await
            .unwrap();
    }

    let claimed = repository
        .claim_due_sends(10, Duration::minutes(5))
        .await
        .unwrap();
    let held = repository
        .claim_due_sends(10, Duration::minutes(5))
        .await
        .unwrap();
    let sent_at: DateTime<Utc> = "2026-12-01T11:00:00Z".parse().unwrap();
    let marked = repository
        .mark_queued_sent(
            &claimed[0],
            &SentMessage {
                id: ProviderMessageId("sent-1".to_owned()),
                thread_id: Some("thread-1".to_owned()),
            },
            sent_at,
        )
        .await
        .unwrap();
    let marked_again = repository
        .mark_queued_sent(
            &claimed[0],
            &SentMessage {
                id: ProviderMessageId("sent-1".to_owned()),
                thread_id: Some("thread-1".to_owned()),
            },
            sent_at,
        )
        .await
        .unwrap();
    repository
        .fail_queued(&claimed[1], SendFailure::NotFound)
        .await
        .unwrap();
    let sent = repository
        .indexed_message(&ada(), &ProviderMessageId("sent-1".to_owned()))
        .await
        .unwrap()
        .unwrap();
    let retried = repository
        .send_by_key(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    let failed = repository
        .send_by_key(&ada(), Uuid::from_u128(3))
        .await
        .unwrap();
    let error = sqlx::query_scalar!(
        "SELECT send_error FROM agent_mailbox_messages WHERE send_key = $1",
        Uuid::from_u128(3)
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    let claimed_ids: Vec<_> = claimed.iter().map(|send| send.id.clone()).collect();
    assert_eq!(
        claimed_ids,
        vec![
            QueueEntry::queued_id(Uuid::from_u128(1)),
            QueueEntry::queued_id(Uuid::from_u128(3)),
        ],
        "only due sends, and the later one waits"
    );
    assert!(held.is_empty(), "a claimed send is held for its lease");
    assert_eq!(claimed[0].send_key, Uuid::from_u128(1));
    assert!(matches!(
        &claimed[0].message,
        QueuedMessage::New(OutgoingMessage { to, cc, subject, text_body })
            if to == &vec!["grace@example.com".to_owned()]
                && cc == &vec!["bob@example.com".to_owned()]
                && subject == "Hello"
                && text_body == "Body"
    ));
    assert!(matches!(
        &claimed[1].message,
        QueuedMessage::Reply { message, reply } if message.0 == "msg-1" && reply.text_body == "Body"
    ));
    assert!(marked);
    assert!(!marked_again, "a sent row is no longer queued");
    assert_eq!(sent.send_state, Some(SendState::Sent));
    assert_eq!(sent.send_at, None);
    assert_eq!(sent.at, sent_at);
    assert_eq!(sent.thread_id.as_deref(), Some("thread-1"));
    assert_eq!(sent.text_body.as_deref(), Some("Body"));
    assert_eq!(
        retried,
        Some(SendRecord::Outcome(SendOutcome::Sent(SentMessage {
            id: ProviderMessageId("sent-1".to_owned()),
            thread_id: Some("thread-1".to_owned()),
        })))
    );
    assert_eq!(failed, Some(SendRecord::Failed));
    assert_eq!(error.as_deref(), Some("not_found"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_send_being_sent_is_not_cancelled_and_its_expired_claim_is_taken_again(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool.clone());
    ready_mailbox(&repository).await;
    repository
        .queue_send(
            &ada(),
            &provisioned().id,
            &queue_entry(1, "2026-12-01T10:00:00Z"),
            100,
        )
        .await
        .unwrap();
    repository
        .index_message(
            &ada(),
            &provisioned().id,
            &IndexedMessage {
                direction: MessageDirection::Outbound,
                send_state: Some(SendState::Sent),
                ..indexed("sent-1", "2026-12-01T09:00:00Z")
            },
            Some(Uuid::from_u128(2)),
        )
        .await
        .unwrap();
    let queued = QueueEntry::queued_id(Uuid::from_u128(1));

    let held = repository
        .claim_due_sends(10, Duration::minutes(5))
        .await
        .unwrap();
    let in_progress = repository.cancel_queued(&ada(), &queued).await.unwrap();
    let while_held = repository
        .claim_due_sends(10, Duration::minutes(5))
        .await
        .unwrap();
    let listed_state = repository
        .indexed_message(&ada(), &queued)
        .await
        .unwrap()
        .unwrap()
        .send_state;
    // A relay that stopped mid-send: its lease runs out at once.
    sqlx::query!(
        "UPDATE agent_mailbox_messages SET send_at = now() - interval '1 second' WHERE message_id = $1",
        queued.0
    )
    .execute(&pool)
    .await
    .unwrap();
    let reclaimed = repository
        .claim_due_sends(10, Duration::minutes(5))
        .await
        .unwrap();
    repository
        .reschedule_queued(&reclaimed[0], "2999-01-01T00:00:00Z".parse().unwrap(), 3)
        .await
        .unwrap();
    let after = repository
        .claim_due_sends(10, Duration::zero())
        .await
        .unwrap();
    let rescheduled = sqlx::query!(
        "SELECT send_state, send_attempts FROM agent_mailbox_messages WHERE send_key = $1",
        Uuid::from_u128(1)
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let not_queued = repository
        .cancel_queued(&ada(), &ProviderMessageId("sent-1".to_owned()))
        .await
        .unwrap();
    let cancelled = repository.cancel_queued(&ada(), &queued).await.unwrap();
    let again = repository.cancel_queued(&ada(), &queued).await.unwrap();
    let sent_by_key = repository
        .send_by_key(&ada(), Uuid::from_u128(2))
        .await
        .unwrap();

    assert_eq!(held.len(), 1);
    assert_eq!(in_progress, CancelQueued::InProgress);
    assert!(while_held.is_empty(), "a claim is held for its lease");
    assert_eq!(listed_state, Some(SendState::Sending));
    assert_eq!(reclaimed.len(), 1, "an expired claim is taken again");
    assert_eq!(reclaimed[0].send_key, Uuid::from_u128(1));
    assert!(after.is_empty());
    assert_eq!(rescheduled.send_state.as_deref(), Some("queued"));
    assert_eq!(rescheduled.send_attempts, 3);
    assert_eq!(not_queued, CancelQueued::NotQueued);
    assert_eq!(cancelled, CancelQueued::Cancelled);
    assert_eq!(again, CancelQueued::NotQueued);
    assert_eq!(
        sent_by_key,
        Some(SendRecord::Outcome(SendOutcome::Sent(SentMessage {
            id: ProviderMessageId("sent-1".to_owned()),
            thread_id: Some("thread-1".to_owned()),
        }))),
        "a send indexed as it went out is found by its key"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_ready_mailbox_is_walked_by_one_claim_at_a_time_until_it_is_recorded_walked(
    pool: PgPool,
) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    repository
        .reserve(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    let not_ready = repository
        .claim_unwalked(Duration::minutes(5))
        .await
        .unwrap();
    repository
        .record_created(&ada(), Uuid::from_u128(1), &provisioned())
        .await
        .unwrap();
    repository
        .mark_ready(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();

    let claimed = repository
        .claim_unwalked(Duration::minutes(5))
        .await
        .unwrap();
    let held = repository
        .claim_unwalked(Duration::minutes(5))
        .await
        .unwrap();
    // A lease already over: the failed walk is due again.
    sqlx::query!("UPDATE agent_mailboxes SET index_walk_after = now()")
        .execute(&repository.pool)
        .await
        .unwrap();
    let retried = repository
        .claim_unwalked(Duration::minutes(5))
        .await
        .unwrap()
        .unwrap();
    repository.record_walked(&retried).await.unwrap();
    sqlx::query!("UPDATE agent_mailboxes SET index_walk_after = now()")
        .execute(&repository.pool)
        .await
        .unwrap();
    let after_walk = repository
        .claim_unwalked(Duration::minutes(5))
        .await
        .unwrap();

    assert_eq!(not_ready, None, "a mailbox is walked once it is ready");
    assert_eq!(
        claimed,
        Some(MailboxWalk {
            agent: ada(),
            mailbox: provisioned().id,
        })
    );
    assert_eq!(held, None, "a claimed walk is held from other walkers");
    assert_eq!(after_walk, None, "a walked mailbox is never walked again");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_ready_mailboxes_have_an_address_to_show(pool: PgPool) {
    const BO: &str = "macro|bo-2@agents.macro.invalid";
    const CY: &str = "macro|cy-3@agents.macro.invalid";
    insert_user(&pool, ADA, true).await;
    insert_user(&pool, BO, true).await;
    insert_user(&pool, CY, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    let bo = MacroUserIdStr::parse_from_str(BO).unwrap().into_owned();
    let cy = MacroUserIdStr::parse_from_str(CY).unwrap().into_owned();

    repository
        .reserve(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    repository
        .record_created(&ada(), Uuid::from_u128(1), &provisioned())
        .await
        .unwrap();
    repository
        .mark_ready(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    repository.reserve(&bo, Uuid::from_u128(2)).await.unwrap();
    repository
        .record_created(
            &bo,
            Uuid::from_u128(2),
            &ProvisionedMailbox {
                id: ProviderMailboxId("inbox-2".to_owned()),
                address: "bo@example.net".to_owned(),
            },
        )
        .await
        .unwrap();

    let addresses = repository.ready_addresses(&[ada(), bo, cy]).await.unwrap();

    assert_eq!(
        addresses,
        vec![MailboxAddress {
            agent: ada(),
            address: "ada@example.net".to_owned(),
        }],
        "an unready mailbox and a missing one show no address"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_expectation_is_extended_never_shortened_capped_and_cleared_once_closed(pool: PgPool) {
    use agent_mailbox_core::expectations::{ExpectedDomain, MailExpectation};
    use agent_mailbox_core::ports::ArrivalOutbox;
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool.clone());
    ready_mailbox(&repository).await;
    let now = Utc::now();
    let expectation = |domain: &str, until: DateTime<Utc>| MailExpectation {
        from_domain: ExpectedDomain::parse(domain).unwrap(),
        until,
    };
    sqlx::query!(
        r#"
        INSERT INTO agent_mailbox_expectations (user_id, from_domain, until)
        VALUES ($1, 'closed.example.org', now() - interval '1 minute')
        "#,
        ADA,
    )
    .execute(&pool)
    .await
    .unwrap();

    let first = repository
        .expect_mail(
            &ada(),
            &expectation("example.com", now + Duration::minutes(30)),
            2,
        )
        .await
        .unwrap();
    let shorter = repository
        .expect_mail(
            &ada(),
            &expectation("example.com", now + Duration::minutes(5)),
            2,
        )
        .await
        .unwrap();
    let second_domain = repository
        .expect_mail(
            &ada(),
            &expectation("example.net", now + Duration::minutes(5)),
            2,
        )
        .await
        .unwrap();
    let past_the_cap = repository
        .expect_mail(
            &ada(),
            &expectation("example.edu", now + Duration::minutes(5)),
            2,
        )
        .await
        .unwrap();
    let held_again = repository
        .expect_mail(
            &ada(),
            &expectation("example.com", now + Duration::minutes(45)),
            2,
        )
        .await
        .unwrap();
    let mut open = repository.open_expectations(&ada()).await.unwrap();
    open.sort_by(|left, right| left.from_domain.as_str().cmp(right.from_domain.as_str()));
    let stored = sqlx::query_scalar!(
        "SELECT count(*) AS \"count!\" FROM agent_mailbox_expectations WHERE user_id = $1",
        ADA,
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    let micros = |at: DateTime<Utc>| at.timestamp_micros();
    assert_eq!(first.map(micros), Some(micros(now + Duration::minutes(30))));
    assert_eq!(shorter, first, "a repeat never shortens the wait");
    assert_eq!(
        second_domain.map(micros),
        Some(micros(now + Duration::minutes(5)))
    );
    assert_eq!(past_the_cap, None, "two open for other domains is the cap");
    assert_eq!(
        held_again.map(micros),
        Some(micros(now + Duration::minutes(45))),
        "extending a domain already held is never refused by the cap"
    );
    assert_eq!(
        open.iter()
            .map(|open| (open.from_domain.as_str(), micros(open.until)))
            .collect::<Vec<_>>(),
        vec![
            ("example.com", micros(now + Duration::minutes(45))),
            ("example.net", micros(now + Duration::minutes(5))),
        ]
    );
    assert_eq!(stored, 2, "the closed expectation was cleared");
}
