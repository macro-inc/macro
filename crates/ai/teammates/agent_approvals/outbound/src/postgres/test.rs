//! Live-database regressions for approval requests, answers and the outbox.
use super::*;
use chrono::TimeDelta;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

const CHANNEL: Uuid = Uuid::from_u128(0xc4a);

async fn team(pool: &PgPool) -> Uuid {
    let account = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES($1,'owner@example.test','owner@example.test',$2)",
        account,
        format!("fixture-{account}")
    )
    .execute(pool)
    .await
    .expect("account");
    sqlx::query!(
        r#"INSERT INTO "User"(id,email,macro_user_id) VALUES('macro|owner@example.test','owner@example.test',$1)"#,
        account
    )
    .execute(pool)
    .await
    .expect("user");
    let team = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO team(id,name,owner_id) VALUES($1,'Fixture','macro|owner@example.test')",
        team
    )
    .execute(pool)
    .await
    .expect("team");
    team
}

fn agent() -> MacroUserIdStr<'static> {
    user("macro|agent@example.test".into()).expect("fixture")
}

fn owner() -> MacroUserIdStr<'static> {
    user("macro|owner@example.test".into()).expect("fixture")
}

fn ask(team: Uuid, expires_at: DateTime<Utc>) -> NewApprovalRequest {
    NewApprovalRequest {
        id: Uuid::now_v7(),
        team,
        agent: agent(),
        channel: CHANNEL,
        danger: AgentApprovalDanger::Payment,
        purpose: "Pay the invoice?".into(),
        screenshot: Some(AgentApprovalScreenshot {
            file_id: "file-1".into(),
            width: 1280,
            height: 800,
        }),
        addressed_to: vec![owner()],
        expires_at,
    }
}

async fn event_kinds(pool: &PgPool, request: Uuid) -> Vec<String> {
    sqlx::query_scalar!(
        "SELECT kind FROM agent_approval_request_events WHERE request_id=$1 ORDER BY id",
        request
    )
    .fetch_all(pool)
    .await
    .expect("events")
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn one_open_request_per_ask_and_lazy_expiry(pool: PgPool) {
    let repository = PgApprovalRepository::new(pool.clone());
    let team = team(&pool).await;

    let ApprovalOpened::Created(first) = repository
        .open(ask(team, Utc::now() + TimeDelta::hours(1)))
        .await
        .expect("open")
    else {
        panic!("expected a new request");
    };
    assert_eq!(first.status, ApprovalStatus::Open);
    assert_eq!(
        first.screenshot,
        Some(AgentApprovalScreenshot {
            file_id: "file-1".into(),
            width: 1280,
            height: 800,
        })
    );
    assert_eq!(event_kinds(&pool, first.id).await, vec!["created"]);

    let ApprovalOpened::Existing(again) = repository
        .open(ask(team, Utc::now() + TimeDelta::hours(1)))
        .await
        .expect("open")
    else {
        panic!("expected the open request");
    };
    assert_eq!(again.id, first.id);
    assert_eq!(event_kinds(&pool, first.id).await, vec!["created"]);

    // Lapse the open request: the next ask expires it and opens a new one.
    sqlx::query!(
        "UPDATE agent_approval_requests SET expires_at=now()-interval '1 second' WHERE id=$1",
        first.id
    )
    .execute(&pool)
    .await
    .expect("lapse");
    let ApprovalOpened::Created(second) = repository
        .open(ask(team, Utc::now() + TimeDelta::hours(1)))
        .await
        .expect("open")
    else {
        panic!("expected a new request after expiry");
    };
    assert_ne!(second.id, first.id);
    let lapsed = repository
        .request(first.id)
        .await
        .expect("read")
        .expect("stored");
    assert_eq!(lapsed.status, ApprovalStatus::Expired);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_answer_commits_once_with_its_event_and_an_approval_is_spent_once(pool: PgPool) {
    let repository = PgApprovalRepository::new(pool.clone());
    let team = team(&pool).await;
    let ApprovalOpened::Created(request) = repository
        .open(ask(team, Utc::now() + TimeDelta::hours(1)))
        .await
        .expect("open")
    else {
        panic!("expected a new request");
    };

    // Not approved: nothing to spend.
    assert!(
        repository
            .mark_used(request.id, AgentApprovalDanger::Payment)
            .await
            .expect("use")
            .is_none()
    );

    let approved = repository
        .answer(request.id, Answer::Approve, &owner())
        .await
        .expect("answer")
        .expect("open request");
    assert_eq!(approved.status, ApprovalStatus::Approved);
    assert_eq!(approved.answered_by, Some(owner()));
    assert!(approved.answered_at.is_some());
    assert!(
        repository
            .answer(request.id, Answer::Decline, &owner())
            .await
            .expect("answer")
            .is_none()
    );
    assert_eq!(
        event_kinds(&pool, request.id).await,
        vec!["created", "answered"]
    );

    // Another danger never spends it.
    assert!(
        repository
            .mark_used(request.id, AgentApprovalDanger::SendMoney)
            .await
            .expect("use")
            .is_none()
    );
    let used = repository
        .mark_used(request.id, AgentApprovalDanger::Payment)
        .await
        .expect("use")
        .expect("approved");
    assert!(used.used_at.is_some());
    assert!(
        repository
            .mark_used(request.id, AgentApprovalDanger::Payment)
            .await
            .expect("use")
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_expired_request_cannot_be_answered(pool: PgPool) {
    let repository = PgApprovalRepository::new(pool.clone());
    let team = team(&pool).await;
    let ApprovalOpened::Created(request) = repository
        .open(ask(team, Utc::now() - TimeDelta::seconds(1)))
        .await
        .expect("open")
    else {
        panic!("expected a new request");
    };
    assert!(
        repository
            .answer(request.id, Answer::Approve, &owner())
            .await
            .expect("answer")
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn delivered_events_leave_the_queue_and_failed_ones_back_off(pool: PgPool) {
    let repository = PgApprovalRepository::new(pool.clone());
    let team = team(&pool).await;
    let ApprovalOpened::Created(request) = repository
        .open(ask(team, Utc::now() + TimeDelta::hours(1)))
        .await
        .expect("open")
    else {
        panic!("expected a new request");
    };
    repository
        .answer(request.id, Answer::Decline, &owner())
        .await
        .expect("answer")
        .expect("open request");

    let due = repository.undelivered_events().await.expect("due");
    assert_eq!(due.len(), 2);
    assert_eq!(due[0].kind, ApprovalEventKind::Created);
    assert_eq!(due[1].kind, ApprovalEventKind::Answered);
    assert_eq!(due[1].request.status, ApprovalStatus::Declined);

    repository.event_delivered(due[0].id).await.expect("mark");
    repository.defer_event(due[1].id).await.expect("defer");
    assert!(
        repository
            .undelivered_events()
            .await
            .expect("due")
            .is_empty()
    );
}
