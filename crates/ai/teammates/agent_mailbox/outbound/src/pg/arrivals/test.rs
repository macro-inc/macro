use std::sync::{Arc, Mutex};

use chrono::Duration;
use hosted_runtimes_core::overcommit::telemetry::WakeReason;
use hosted_runtimes_core::ports::{AgentWakeRequest, AgentWakeRequests, WakeRequest};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use teammate_events::outbound::pg::PgTeammateEventWriter;

use super::*;
use agent_mailbox_core::models::InjectionRisk;
use agent_mailbox_core::ports::AgentMailboxRepository;
use crate::pg::test::{ADA, ada, indexed, insert_user, provisioned, ready_mailbox};

const TRACEPARENT: &str = "00-11111111111111111111111111111111-2222222222222222-01";

/// Records each wake request with the id of the transaction it ran in.
#[derive(Clone, Default)]
struct RecordingWakes {
    requests: Arc<Mutex<Vec<(i64, WakeRequest)>>>,
}

impl AgentWakeRequests<PgConnection> for RecordingWakes {
    type Err = sqlx::Error;

    async fn request_agent_wake_in(
        &self,
        transaction: &mut PgConnection,
        _agent: &MacroUserIdStr<'_>,
        request: &WakeRequest,
        _now: DateTime<Utc>,
    ) -> Result<AgentWakeRequest, sqlx::Error> {
        let transaction_id =
            sqlx::query_scalar!(r#"SELECT pg_current_xact_id()::text::bigint AS "id!""#)
                .fetch_one(transaction)
                .await?;
        self.requests
            .lock()
            .unwrap()
            .push((transaction_id, request.clone()));
        Ok(AgentWakeRequest::Requested)
    }
}

type Outbox = PgArrivalOutbox<PgTeammateEventWriter<RecordingWakes>>;

fn outbox(repository: &PgAgentMailboxRepository) -> (Outbox, RecordingWakes) {
    let wakes = RecordingWakes::default();
    (
        PgArrivalOutbox::new(
            repository.clone(),
            PgTeammateEventWriter::new(wakes.clone()),
        ),
        wakes,
    )
}

fn received(message: &str, disposition: Disposition) -> ReceivedMail {
    ReceivedMail {
        mailbox: ProviderMailboxId("inbox-1".to_owned()),
        message: ProviderMessageId(message.to_owned()),
        agent: ada(),
        received_at: "2026-12-01T10:00:00Z".parse().unwrap(),
        injection_risk: InjectionRisk::Medium,
        disposition,
        expected_from_domain: None,
        traceparent: Some(TRACEPARENT.to_owned()),
    }
}

/// The agent's logged teammate events: kind, payload, traceparent, and the
/// (32-bit) id of the transaction that wrote each.
async fn logged_events(pool: &PgPool) -> Vec<(String, serde_json::Value, Option<String>, i64)> {
    sqlx::query!(
        r#"
        SELECT kind, payload, traceparent, xmin::text::bigint AS "transaction_id!"
        FROM teammate_event WHERE agent_user_id = $1 ORDER BY seq
        "#,
        ADA,
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|row| (row.kind, row.payload, row.traceparent, row.transaction_id))
    .collect()
}

/// Whether the transaction a wake request ran in committed.
async fn committed(pool: &PgPool, transaction_id: i64) -> bool {
    sqlx::query_scalar!(
        r#"SELECT pg_xact_status($1::text::xid8) = 'committed' AS "committed!""#,
        transaction_id.to_string(),
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

/// A transaction id as `xmin` shows it: its low 32 bits.
fn short(transaction_id: i64) -> i64 {
    transaction_id & 0xFFFF_FFFF
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn recording_mail_the_agent_hears_of_emits_one_event_and_asks_for_the_wake_in_its_transaction(
    pool: PgPool,
) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool.clone());
    ready_mailbox(&repository).await;
    let (outbox, wakes) = outbox(&repository);

    let recorded = outbox
        .record_received(
            &received("msg-1", Disposition::Wake),
            &indexed("msg-1", "2026-12-01T10:00:00Z"),
        )
        .await
        .unwrap();
    let repeat = outbox
        .record_received(
            &received("msg-1", Disposition::Wake),
            &indexed("msg-1", "2026-12-01T10:00:00Z"),
        )
        .await
        .unwrap();
    let automated = outbox
        .record_received(
            &received("msg-2", Disposition::Automated),
            &indexed("msg-2", "2026-12-01T10:00:00Z"),
        )
        .await
        .unwrap();

    assert!(recorded);
    assert!(!repeat);
    assert!(automated, "automated mail is indexed");
    let events = logged_events(&pool).await;
    let requests = wakes.requests.lock().unwrap().clone();
    assert_eq!(
        requests
            .iter()
            .map(|(_, request)| request.clone())
            .collect::<Vec<_>>(),
        vec![WakeRequest {
            cause: WakeReason::Event,
            traceparent: Some(TRACEPARENT.to_owned()),
        }],
        "one wake, for the one recording that told the agent, in the mail's trace"
    );
    let (wake_transaction, _) = requests[0];
    assert!(committed(&pool, wake_transaction).await);
    assert_eq!(
        events,
        vec![(
            "mail.received".to_owned(),
            serde_json::json!({ "providerMailboxId": "inbox-1", "messageId": "msg-1" }),
            Some(TRACEPARENT.to_owned()),
            short(wake_transaction),
        )],
        "exactly one event, ids only, in the mail's trace, written with the wake request"
    );
    let mail_transaction = sqlx::query_scalar!(
        r#"SELECT xmin::text::bigint AS "id!" FROM agent_mailbox_messages WHERE message_id = 'msg-1'"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        mail_transaction,
        short(wake_transaction),
        "the mail, its event and its wake commit together"
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_recording_that_rolls_back_leaves_no_event_and_its_wake_request_rolls_back_with_it(
    pool: PgPool,
) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool.clone());
    ready_mailbox(&repository).await;
    let (outbox, wakes) = outbox(&repository);
    outbox
        .record_received(
            &received("msg-1", Disposition::Automated),
            &indexed("msg-1", "2026-12-01T10:00:00Z"),
        )
        .await
        .unwrap();

    // A redelivery that now screens as a wake (an expectation opened in
    // between) finds the message recorded: its event is emitted first, then
    // rolled back with the rest of the transaction.
    let redelivered = outbox
        .record_received(
            &received("msg-1", Disposition::Wake),
            &indexed("msg-1", "2026-12-01T10:00:00Z"),
        )
        .await
        .unwrap();

    assert!(!redelivered);
    assert!(logged_events(&pool).await.is_empty());
    let requests = wakes.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1, "the wake was asked for inside it");
    assert!(
        !committed(&pool, requests[0].0).await,
        "and rolled back with it"
    );
    let disposition = sqlx::query_scalar!(
        "SELECT disposition FROM agent_mailbox_messages WHERE message_id = 'msg-1'"
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(disposition.as_deref(), Some("automated"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_delivery_finds_only_a_ready_mailbox_by_its_provider_id(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    let (outbox, _) = outbox(&repository);
    repository
        .reserve(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    repository
        .record_created(&ada(), Uuid::from_u128(1), &provisioned())
        .await
        .unwrap();

    let before_ready = outbox.mailbox_by_provider(&provisioned().id).await.unwrap();
    repository
        .mark_ready(&ada(), Uuid::from_u128(1))
        .await
        .unwrap();
    let ready = outbox.mailbox_by_provider(&provisioned().id).await.unwrap();
    let other = outbox
        .mailbox_by_provider(&ProviderMailboxId("inbox-2".to_owned()))
        .await
        .unwrap();

    assert_eq!(before_ready, None);
    assert_eq!(ready.map(|mailbox| mailbox.agent), Some(ada()));
    assert_eq!(other, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn received_mail_is_recorded_once_and_only_mail_the_agent_hears_of_is_published(
    pool: PgPool,
) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool);
    ready_mailbox(&repository).await;
    let (outbox, _) = outbox(&repository);
    let wake = received("msg-1", Disposition::Wake);

    outbox
        .record_received(&wake, &indexed("msg-1", "2026-12-01T10:00:00Z"))
        .await
        .unwrap();
    outbox
        .record_received(
            &received("msg-2", Disposition::Automated),
            &indexed("msg-2", "2026-12-01T10:00:00Z"),
        )
        .await
        .unwrap();
    let claimed = outbox.claim_due(10, Duration::minutes(1)).await.unwrap();
    let held = outbox.claim_due(10, Duration::minutes(1)).await.unwrap();

    assert_eq!(
        claimed
            .iter()
            .map(|unpublished| unpublished.mail.clone())
            .collect::<Vec<_>>(),
        vec![wake],
        "the stored row reads back whole"
    );
    assert!(held.is_empty(), "a claimed row is held for the lease");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_published_row_is_done_and_a_deferred_one_waits(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool.clone());
    ready_mailbox(&repository).await;
    let (outbox, _) = outbox(&repository);
    for message in ["msg-1", "msg-2"] {
        outbox
            .record_received(
                &received(message, Disposition::Wake),
                &indexed(message, "2026-12-01T10:00:00Z"),
            )
            .await
            .unwrap();
    }

    let mut claimed = outbox.claim_due(10, Duration::zero()).await.unwrap();
    claimed.sort_by(|left, right| left.mail.message.0.cmp(&right.mail.message.0));
    outbox.mark_published(&claimed[0]).await.unwrap();
    outbox.defer(&claimed[1]).await.unwrap();
    let after = outbox.claim_due(10, Duration::zero()).await.unwrap();
    let attempts = sqlx::query_scalar!(
        "SELECT attempts FROM agent_mailbox_messages WHERE message_id = 'msg-2'"
    )
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(claimed.len(), 2);
    assert!(
        after.is_empty(),
        "published is done; deferred waits for its retry"
    );
    assert_eq!(attempts, 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_released_mailbox_takes_its_mail(pool: PgPool) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool.clone());
    ready_mailbox(&repository).await;
    let (outbox, _) = outbox(&repository);
    outbox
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
async fn mail_a_walk_indexed_first_still_tells_the_agent_once_and_a_walk_never_undoes_it(
    pool: PgPool,
) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool.clone());
    ready_mailbox(&repository).await;
    let (outbox, _) = outbox(&repository);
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
    let nothing_due = outbox.claim_due(10, Duration::zero()).await.unwrap();
    let recorded = outbox
        .record_received(&wake, &indexed("msg-1", "2026-12-01T10:00:00Z"))
        .await
        .unwrap();
    let repeat = outbox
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
    let claimed = outbox.claim_due(10, Duration::zero()).await.unwrap();

    assert!(nothing_due.is_empty(), "a walked message never wakes");
    assert!(recorded, "the webhook's delivery still records the wake");
    assert!(!repeat);
    assert_eq!(
        claimed
            .iter()
            .map(|unpublished| unpublished.mail.clone())
            .collect::<Vec<_>>(),
        vec![wake]
    );
    assert_eq!(logged_events(&pool).await.len(), 1, "one event in all");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_agent_catches_up_on_only_the_mail_that_woke_it_from_its_cursor_in_recording_order(
    pool: PgPool,
) {
    insert_user(&pool, ADA, true).await;
    let repository = PgAgentMailboxRepository::new(pool.clone());
    ready_mailbox(&repository).await;
    let (outbox, _) = outbox(&repository);
    // Automated mail only its expectation let wake the agent names it.
    let mut first = received("msg-1", Disposition::Wake);
    first.expected_from_domain =
        Some(agent_mailbox_core::expectations::ExpectedDomain::parse("example.com").unwrap());
    let screened = received("msg-2", Disposition::Automated);
    // High-risk mail reaches the agent too, which tells its owner.
    let second = received("msg-3", Disposition::HighRisk);
    for mail in [&first, &screened, &second] {
        outbox
            .record_received(mail, &indexed(&mail.message.0, "2026-12-01T10:00:00Z"))
            .await
            .unwrap();
    }

    let all = repository.wake_arrivals(&ada(), None, 50).await.unwrap();
    let after_first = repository
        .wake_arrivals(&ada(), Some(all[0].event_id), 50)
        .await
        .unwrap();
    let mut claimed = outbox.claim_due(10, Duration::zero()).await.unwrap();
    claimed.sort_by(|left, right| left.mail.message.0.cmp(&right.mail.message.0));

    let ids = |arrivals: &[agent_mailbox_core::models::WakeArrival]| {
        arrivals
            .iter()
            .map(|arrival| arrival.message_id.0.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        ids(&all),
        vec!["msg-1", "msg-3"],
        "in recording order, automated mail left out"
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
        claimed
            .iter()
            .map(|unpublished| (unpublished.mail.clone(), unpublished.event_id))
            .collect::<Vec<_>>(),
        vec![(first, all[0].event_id), (second, all[1].event_id)],
        "the relay reads it back as recorded, under the event id the agent catches up by"
    );
    assert_eq!(all[0].injection_risk, InjectionRisk::Medium);
    assert_eq!(
        logged_events(&pool)
            .await
            .into_iter()
            .map(|(kind, payload, _, _)| (kind, payload["messageId"].clone()))
            .collect::<Vec<_>>(),
        vec![
            ("mail.received".to_owned(), serde_json::json!("msg-1")),
            ("mail.received".to_owned(), serde_json::json!("msg-3")),
        ],
        "one event per message the agent hears of, high-risk mail too"
    );
}
