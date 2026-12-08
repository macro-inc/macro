use super::*;
use notification_core::{
    models::{
        email_notification_digest::{BulkDigestStateMachine, StateMachineDecisionA},
        queue_message::{QueueMessage, RawQueueMessage},
    },
    ports::NotificationQueue,
    service::{NotificationIngress, NotificationIngressService},
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

struct FailFirstQueue {
    attempts: AtomicUsize,
    published: Mutex<Vec<serde_json::Value>>,
}

/// Shares one `FailFirstQueue` between the service and the assertions; a
/// local type, since the orphan rule rules out implementing the port for
/// `Arc<FailFirstQueue>` outside its crate.
#[derive(Clone)]
struct SharedFailFirstQueue(Arc<FailFirstQueue>);

impl NotificationQueue for SharedFailFirstQueue {
    async fn publish<'a, T: Serialize + Send + Sync, U: Serialize + Send + Sync>(
        &self,
        messages: Vec<QueueMessage<'a, T, U>>,
    ) -> Result<(), Report> {
        if self.0.attempts.fetch_add(1, Ordering::SeqCst) == 0 {
            return Err(rootcause::report!("delivery queue is unavailable"));
        }
        self.0.published.lock().unwrap().extend(
            messages
                .into_iter()
                .map(|message| serde_json::to_value(message).unwrap()),
        );
        Ok(())
    }

    async fn receive_messages(&self) -> Result<Vec<RawQueueMessage>, Report> {
        Ok(Vec::new())
    }

    async fn delete_message(&self, _receipt_handle: &str) -> Result<(), Report> {
        Ok(())
    }
}

struct NoDigest;
impl BulkDigestStateMachine for NoDigest {
    async fn ingest<T: Serialize + Send + Sync + 'static>(
        &self,
        _notification: UserNotificationRow<Arc<T>>,
    ) -> Result<StateMachineDecisionA, Report> {
        Err(rootcause::report!(
            "digest delivery is not used in this test"
        ))
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn failed_publication_retries_original_recipients_without_resetting_state(
    pool: Pool<Postgres>,
) {
    let queue = SharedFailFirstQueue(Arc::new(FailFirstQueue {
        attempts: AtomicUsize::new(0),
        published: Mutex::new(Vec::new()),
    }));
    let service = NotificationIngressService::new(
        DbNotificationRepository::new(pool.clone()),
        queue.clone(),
        NoDigest,
    );
    let id = Uuid::now_v7();
    let recipient = test_user("recipient@test.com");
    let unseen_recipient = test_user("unseen@test.com");
    let builder = SendNotificationRequestBuilder {
        notification_entity: EntityType::Document.with_entity_str("doc-1"),
        secondary_notification_entity: None,
        notification: TestNotification {
            message: "hello".to_owned(),
        },
        sender_id: None,
        recipient_ids: HashSet::from([recipient.clone(), unseen_recipient.clone()]),
    };
    assert!(
        service
            .send_notification(builder.clone().into_request_with_id(id).with_conn_gateway())
            .await
            .is_err()
    );
    let rows = pool
        .mark_notifications_seen(&recipient, &[id])
        .await
        .unwrap();
    assert_eq!(rows.len(), 1);
    let viewed_at = rows[0].viewed_at;
    assert_eq!(rows[0].state, NotificationState::Seen);

    let mut retry = builder.clone();
    retry.recipient_ids.insert(test_user("unexpected@test.com"));
    let result = service
        .send_notification(retry.into_request_with_id(id).with_conn_gateway())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        result.notified_recipients,
        HashSet::from([unseen_recipient.clone()])
    );
    assert_eq!(queue.0.published.lock().unwrap().len(), 1);

    let duplicate = service
        .send_notification(builder.into_request_with_id(id).with_conn_gateway())
        .await
        .unwrap()
        .unwrap();
    assert!(duplicate.notified_recipients.is_empty());
    assert_eq!(queue.0.attempts.load(Ordering::SeqCst), 2);
    let stored = sqlx::query!(r#"SELECT user_id, state AS "state: NotificationState", seen_at::timestamptz AS viewed_at FROM user_notification WHERE notification_id = $1 ORDER BY user_id"#, id).fetch_all(&pool).await.unwrap();
    assert_eq!(stored.len(), 2);
    assert_eq!(stored[0].user_id, recipient.as_ref());
    assert_eq!(stored[0].state, NotificationState::Seen);
    assert_eq!(stored[0].viewed_at, viewed_at);
    assert_eq!(stored[1].user_id, unseen_recipient.as_ref());
    assert_eq!(stored[1].state, NotificationState::Unseen);
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TestTeamJoinNotification;

impl Notification for TestTeamJoinNotification {
    const TYPE_NAME: &'static str = "team_member_joined";
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn team_join_publication_checks_role_and_preferences_on_insert_and_retry(
    pool: Pool<Postgres>,
) -> Result<(), Report> {
    sqlx::raw_sql(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        SELECT lpad(ordinality::text, 32, '0')::uuid, email, email, 'cus_' || ordinality
        FROM unnest(ARRAY[
            'owner@example.com', 'demoted@example.com', 'muted-later@example.com',
            'muted-first@example.com', 'member@example.com'
        ]) WITH ORDINALITY AS users(email, ordinality);

        INSERT INTO "User" (id, email, macro_user_id)
        SELECT 'macro|' || email, email, id FROM macro_user
        WHERE stripe_customer_id IN ('cus_1', 'cus_2', 'cus_3', 'cus_4', 'cus_5');

        INSERT INTO team (id, name, owner_id)
        VALUES ('00000000-0000-0000-0000-000000000001', 'Engineering', 'macro|owner@example.com');

        INSERT INTO team_user (user_id, team_id, team_role) VALUES
            ('macro|owner@example.com', '00000000-0000-0000-0000-000000000001', 'owner'),
            ('macro|demoted@example.com', '00000000-0000-0000-0000-000000000001', 'admin'),
            ('macro|muted-later@example.com', '00000000-0000-0000-0000-000000000001', 'admin'),
            ('macro|muted-first@example.com', '00000000-0000-0000-0000-000000000001', 'admin'),
            ('macro|member@example.com', '00000000-0000-0000-0000-000000000001', 'member');
        "#,
    )
    .execute(&pool)
    .await?;

    let queue = SharedFailFirstQueue(Arc::new(FailFirstQueue {
        attempts: AtomicUsize::new(0),
        published: Mutex::new(Vec::new()),
    }));
    let service = NotificationIngressService::new(
        DbNotificationRepository::new(pool.clone()),
        queue.clone(),
        NoDigest,
    );
    let owner = test_user("owner@example.com");
    let demoted = test_user("demoted@example.com");
    let muted_later = test_user("muted-later@example.com");
    let muted_first = test_user("muted-first@example.com");
    let member = test_user("member@example.com");
    pool.disable_notification_type(muted_first.clone(), "team_member_joined")
        .await?;

    let id = Uuid::now_v7();
    let builder = SendNotificationRequestBuilder {
        notification_entity: EntityType::Team
            .with_entity_str("00000000-0000-0000-0000-000000000001"),
        secondary_notification_entity: None,
        notification: TestTeamJoinNotification,
        sender_id: None,
        recipient_ids: HashSet::from([
            owner.clone(),
            demoted.clone(),
            muted_later.clone(),
            muted_first.clone(),
            member.clone(),
        ]),
    };
    assert!(
        service
            .send_notification(builder.clone().into_request_with_id(id).with_conn_gateway())
            .await
            .is_err()
    );
    for recipient in [owner.clone(), demoted.clone(), muted_later.clone()] {
        assert!(
            pool.get_user_notification_by_id::<serde_json::Value>(recipient, id)
                .await?
                .is_some()
        );
    }
    for recipient in [muted_first.clone(), member] {
        assert!(
            pool.get_user_notification_by_id::<serde_json::Value>(recipient, id)
                .await?
                .is_none()
        );
    }

    sqlx::raw_sql(
        "UPDATE team_user SET team_role = 'member' WHERE user_id = 'macro|demoted@example.com'",
    )
    .execute(&pool)
    .await?;
    pool.disable_notification_type(muted_later, "team_member_joined")
        .await?;
    pool.enable_notification_type(muted_first, "team_member_joined")
        .await?;

    let result = service
        .send_notification(builder.into_request_with_id(id).with_conn_gateway())
        .await
        .expect("retry should queue the remaining eligible recipient")
        .expect("the notification already exists");
    assert_eq!(result.notified_recipients, HashSet::from([owner.clone()]));
    let messages = queue.0.published.lock().expect("queue mutex");
    assert_eq!(messages.len(), 1);
    assert_eq!(
        messages[0]["content"]["ConnGateway"]["recipients"],
        serde_json::json!([owner])
    );
    Ok(())
}
