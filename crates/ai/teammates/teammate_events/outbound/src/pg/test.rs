use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{DateTime, Utc};
use hosted_runtimes_core::ports::AgentWakeRequest;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use super::*;
use teammate_events_core::event::{ComputerControl, MessagePosted, UsageRestored};
use teammate_events_core::ports::{EventSignals, EventSubscription};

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
        let transaction_id = sqlx::query_scalar!(r#"SELECT txid_current() AS "id!""#)
            .fetch_one(transaction)
            .await?;
        self.requests
            .lock()
            .unwrap()
            .push((transaction_id, request.clone()));
        Ok(AgentWakeRequest::Requested)
    }
}

async fn insert_agent(pool: &PgPool) -> MacroUserIdStr<'static> {
    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ('b1111111-1111-1111-1111-111111111111', 'ada', 'ada@agents.macro.invalid', 'cus_ada')
        "#,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO "User" (id, email, macro_user_id, "isAgent")
        VALUES ('macro|ada@agents.macro.invalid', 'ada@agents.macro.invalid',
                'b1111111-1111-1111-1111-111111111111', TRUE)
        "#,
    )
    .execute(pool)
    .await
    .unwrap();
    MacroUserIdStr::try_from("macro|ada@agents.macro.invalid".to_owned()).unwrap()
}

fn message(id: u128) -> TeammateEvent {
    TeammateEvent::MessagePosted(MessagePosted {
        channel_id: Uuid::from_u128(1),
        message_id: Uuid::from_u128(id),
    })
}

const TRACEPARENT: &str = "00-11111111111111111111111111111111-2222222222222222-01";

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn events_get_seqs_in_order_once_per_dedupe_key_and_wake_in_their_transaction(pool: PgPool) {
    let agent = insert_agent(&pool).await;
    let wakes = RecordingWakes::default();
    let writer = PgTeammateEventWriter::new(wakes.clone());
    let log = PgTeammateEventLog::new(pool.clone());

    let mut transaction = pool.begin().await.unwrap();
    let transaction_id = sqlx::query_scalar!(r#"SELECT txid_current() AS "id!""#)
        .fetch_one(&mut *transaction)
        .await
        .unwrap();
    let first = writer
        .emit(
            &mut transaction,
            &agent,
            &message(10),
            &DedupeKey::new("message.posted:10").unwrap(),
            Some(TRACEPARENT),
        )
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    assert_eq!(first, Emitted::Inserted { seq: 1 });
    assert_eq!(
        *wakes.requests.lock().unwrap(),
        vec![(
            transaction_id,
            WakeRequest {
                cause: WakeReason::Event,
                traceparent: Some(TRACEPARENT.to_owned()),
            }
        )]
    );

    let mut transaction = pool.begin().await.unwrap();
    let second = writer
        .emit(
            &mut transaction,
            &agent,
            &message(11),
            &DedupeKey::new("message.posted:11").unwrap(),
            None,
        )
        .await
        .unwrap();
    let retried = writer
        .emit(
            &mut transaction,
            &agent,
            &message(10),
            &DedupeKey::new("message.posted:10").unwrap(),
            None,
        )
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    assert_eq!(second, Emitted::Inserted { seq: 2 });
    assert_eq!(retried, Emitted::Duplicate);
    assert_eq!(
        wakes.requests.lock().unwrap().len(),
        2,
        "a duplicate wakes nothing"
    );

    // A rolled-back producer leaves no event and hands out no seq.
    let mut transaction = pool.begin().await.unwrap();
    writer
        .emit(
            &mut transaction,
            &agent,
            &message(12),
            &DedupeKey::new("message.posted:12").unwrap(),
            None,
        )
        .await
        .unwrap();
    transaction.rollback().await.unwrap();

    let mut transaction = pool.begin().await.unwrap();
    let third = writer
        .emit(
            &mut transaction,
            &agent,
            &message(13),
            &DedupeKey::new("message.posted:13").unwrap(),
            None,
        )
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    assert_eq!(third, Emitted::Inserted { seq: 3 });

    let events = log.list_after(&agent, 0, 100).await.unwrap();
    assert_eq!(
        events
            .iter()
            .map(|event| (event.seq, event.event.clone(), event.traceparent.clone()))
            .collect::<Vec<_>>(),
        vec![
            (1, message(10), Some(TRACEPARENT.to_owned())),
            (2, message(11), None),
            (3, message(13), None),
        ]
    );
    assert_eq!(
        log.list_after(&agent, 1, 1)
            .await
            .unwrap()
            .into_iter()
            .map(|event| event.seq)
            .collect::<Vec<_>>(),
        vec![2]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_newer_event_replaces_only_an_unacked_one_with_its_coalesce_key(pool: PgPool) {
    let agent = insert_agent(&pool).await;
    let wakes = RecordingWakes::default();
    let writer = PgTeammateEventWriter::new(wakes.clone());
    let log = PgTeammateEventLog::new(pool.clone());
    let taken = TeammateEvent::ComputerControlTaken(ComputerControl {
        drive_id: "drive_1".to_owned(),
    });
    let returned = TeammateEvent::ComputerControlReturned(ComputerControl {
        drive_id: "drive_1".to_owned(),
    });
    let other_drive = TeammateEvent::ComputerControlTaken(ComputerControl {
        drive_id: "drive_2".to_owned(),
    });

    let mut transaction = pool.begin().await.unwrap();
    let emitted = [
        writer
            .emit(
                &mut transaction,
                &agent,
                &taken,
                &DedupeKey::new("drive_1:taken").unwrap(),
                None,
            )
            .await
            .unwrap(),
        writer
            .emit(
                &mut transaction,
                &agent,
                &other_drive,
                &DedupeKey::new("drive_2:taken").unwrap(),
                None,
            )
            .await
            .unwrap(),
        writer
            .emit(
                &mut transaction,
                &agent,
                &returned,
                &DedupeKey::new("drive_1:returned").unwrap(),
                None,
            )
            .await
            .unwrap(),
    ];
    transaction.commit().await.unwrap();
    assert_eq!(
        emitted,
        [
            Emitted::Inserted { seq: 1 },
            Emitted::Inserted { seq: 2 },
            Emitted::Coalesced {
                seq: 3,
                replaced: 1
            },
        ]
    );
    assert!(
        wakes.requests.lock().unwrap().is_empty(),
        "control events don't wake"
    );

    // Once acked, the drive's last phase is history and stays.
    assert_eq!(log.ack(&agent, 3).await.unwrap(), Some(3));
    let mut transaction = pool.begin().await.unwrap();
    let again = writer
        .emit(
            &mut transaction,
            &agent,
            &taken,
            &DedupeKey::new("drive_1:taken:2").unwrap(),
            None,
        )
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    assert_eq!(again, Emitted::Inserted { seq: 4 });
    assert_eq!(
        log.list_after(&agent, 0, 100)
            .await
            .unwrap()
            .into_iter()
            .map(|event| (event.seq, event.event))
            .collect::<Vec<_>>(),
        vec![(2, other_drive), (3, returned), (4, taken)]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_full_log_writes_one_overflow_marker_then_drops_until_acked(pool: PgPool) {
    let agent = insert_agent(&pool).await;
    let wakes = RecordingWakes::default();
    let writer = PgTeammateEventWriter::new(wakes.clone());
    let log = PgTeammateEventLog::new(pool.clone());
    // 2,000 unacked messages, the pending cap.
    sqlx::query!(
        r#"
        INSERT INTO teammate_event_head (agent_user_id, next_seq)
        VALUES ('macro|ada@agents.macro.invalid', 2001)
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO teammate_event (agent_user_id, seq, id, kind, dedupe_key, payload)
        SELECT 'macro|ada@agents.macro.invalid', seq, md5(seq::text)::uuid, 'message.posted',
               'message.posted:' || seq,
               jsonb_build_object('channelId', '00000000-0000-0000-0000-000000000001',
                                  'messageId', '00000000-0000-0000-0000-000000000001')
        FROM generate_series(1, 2000) AS seq
        "#,
    )
    .execute(&pool)
    .await
    .unwrap();

    let restored = TeammateEvent::UsageRestored(UsageRestored {
        pause_id: Uuid::from_u128(7),
    });
    let mut transaction = pool.begin().await.unwrap();
    let emitted = [
        writer
            .emit(
                &mut transaction,
                &agent,
                &message(1),
                &DedupeKey::new("message.posted:a").unwrap(),
                None,
            )
            .await
            .unwrap(),
        writer
            .emit(
                &mut transaction,
                &agent,
                &message(2),
                &DedupeKey::new("message.posted:b").unwrap(),
                None,
            )
            .await
            .unwrap(),
        writer
            .emit(
                &mut transaction,
                &agent,
                &restored,
                &DedupeKey::new("usage.restored:7").unwrap(),
                None,
            )
            .await
            .unwrap(),
    ];
    transaction.commit().await.unwrap();
    assert_eq!(
        emitted,
        [
            Emitted::Overflowed { seq: 2001 },
            Emitted::Dropped,
            Emitted::Dropped,
        ]
    );
    assert_eq!(wakes.requests.lock().unwrap().len(), 1, "the marker wakes");
    assert_eq!(
        log.list_after(&agent, 2000, 100)
            .await
            .unwrap()
            .into_iter()
            .map(|event| (event.seq, event.event))
            .collect::<Vec<_>>(),
        vec![(
            2001,
            TeammateEvent::EventsOverflowed(EventsOverflowed { from_seq: 2001 })
        )]
    );

    assert_eq!(log.ack(&agent, 2001).await.unwrap(), Some(2001));
    let mut transaction = pool.begin().await.unwrap();
    let after_ack = writer
        .emit(
            &mut transaction,
            &agent,
            &message(3),
            &DedupeKey::new("message.posted:c").unwrap(),
            None,
        )
        .await
        .unwrap();
    transaction.commit().await.unwrap();
    assert_eq!(after_ack, Emitted::Inserted { seq: 2002 });
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn acks_only_move_forward_over_issued_seqs(pool: PgPool) {
    let agent = insert_agent(&pool).await;
    let writer = PgTeammateEventWriter::new(RecordingWakes::default());
    let log = PgTeammateEventLog::new(pool.clone());
    assert_eq!(log.acked_seq(&agent).await.unwrap(), 0);
    assert_eq!(log.ack(&agent, 1).await.unwrap(), None, "no log yet");

    let mut transaction = pool.begin().await.unwrap();
    for id in 1..=3 {
        writer
            .emit(
                &mut transaction,
                &agent,
                &message(id),
                &DedupeKey::new(format!("message.posted:{id}")).unwrap(),
                None,
            )
            .await
            .unwrap();
    }
    transaction.commit().await.unwrap();

    assert_eq!(log.ack(&agent, 2).await.unwrap(), Some(2));
    assert_eq!(log.ack(&agent, 1).await.unwrap(), Some(2));
    assert_eq!(log.ack(&agent, 4).await.unwrap(), None);
    assert_eq!(log.acked_seq(&agent).await.unwrap(), 2);
    let acked_at = sqlx::query_scalar!(
        "SELECT acked_at FROM teammate_event_head WHERE agent_user_id = $1",
        agent.as_ref(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(acked_at.is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_subscription_hears_its_agents_commit(pool: PgPool) {
    let agent = insert_agent(&pool).await;
    let tracker = TaskTracker::new();
    let shutdown = CancellationToken::new();
    let signals = PgEventSignals::listen(pool.clone(), &tracker, shutdown.clone()).await;
    let mut subscription = signals.subscribe(&agent);
    let writer = PgTeammateEventWriter::new(RecordingWakes::default());

    let mut transaction = pool.begin().await.unwrap();
    writer
        .emit(
            &mut transaction,
            &agent,
            &message(1),
            &DedupeKey::new("message.posted:1").unwrap(),
            None,
        )
        .await
        .unwrap();
    transaction.commit().await.unwrap();

    tokio::time::timeout(Duration::from_secs(10), subscription.changed())
        .await
        .expect("the commit is heard");
    shutdown.cancel();
    tracker.close();
    tracker.wait().await;
}
