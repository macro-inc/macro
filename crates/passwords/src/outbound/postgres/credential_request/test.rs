//! Live-database regressions for credential requests and their answers.
use super::*;
use crate::{
    domain::{
        agent::{
            AgentAction, StoredRequestStatus,
            credential_request::CredentialNeed,
            ports::{
                AccessTransition, AgentRepository, Expected, NewRequest, RequestLimits,
                RequestOutcome,
            },
        },
        models::{Grant, GranteeKind, Permission},
    },
    outbound::postgres::test::support::folder_fixture,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;

const LIMITS: RequestLimits = RequestLimits {
    denied_cooldown: chrono::TimeDelta::hours(1),
    max_new_requests: 20,
    window: chrono::TimeDelta::hours(1),
};
const CHANNEL: Uuid = Uuid::from_u128(0xc4a);

async fn agent_account(pool: &PgPool) -> MacroUserIdStr<'static> {
    let account = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES($1,'agent@example.test','agent@example.test',$2)",
        account,
        format!("fixture-{account}")
    )
    .execute(pool)
    .await
    .expect("account");
    sqlx::query!(
        r#"INSERT INTO "User"(id,email,macro_user_id,"isAgent") VALUES('macro|agent@example.test','agent@example.test',$1,true)"#,
        account
    )
    .execute(pool)
    .await
    .expect("user");
    user("macro|agent@example.test".into()).expect("fixture")
}

fn ask(team: TeamId, agent: &MacroUserIdStr<'static>, host: Option<&str>) -> NewCredentialRequest {
    NewCredentialRequest {
        id: Uuid::now_v7(),
        team,
        agent: agent.clone(),
        channel: CHANNEL,
        need: CredentialNeed::Login,
        host: host.map(str::to_owned),
        purpose: "Download invoices".into(),
        addressed_to: vec![agent.clone()],
        wake: WakeId(Uuid::now_v7()),
        expires_at: Utc::now() + chrono::TimeDelta::hours(24),
        limits: LIMITS,
    }
}

async fn status(pool: &PgPool, request: Uuid) -> String {
    sqlx::query_scalar!(
        "SELECT status FROM password_agent_credential_requests WHERE id=$1",
        request
    )
    .fetch_one(pool)
    .await
    .expect("status")
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn one_open_request_per_ask_lazy_expiry_and_rate_limit(pool: PgPool) {
    let (repository, _, record) = folder_fixture(pool.clone()).await;
    let team = record.metadata.team_id;
    let agent = agent_account(&pool).await;

    let CredentialRequestOpened::Created(first) = repository
        .open_credential_request(ask(team, &agent, Some("example.test")))
        .await
        .expect("open")
    else {
        panic!("expected a new request");
    };
    let CredentialRequestOpened::Existing(again) = repository
        .open_credential_request(ask(team, &agent, Some("example.test")))
        .await
        .expect("again")
    else {
        panic!("expected the open request");
    };
    assert_eq!(again.id, first.id);
    assert_eq!(again.addressed_to, vec![agent.clone()]);
    // A null host is its own ask.
    let CredentialRequestOpened::Created(hostless) = repository
        .open_credential_request(ask(team, &agent, None))
        .await
        .expect("hostless")
    else {
        panic!("expected a new request");
    };
    assert!(matches!(
        repository
            .open_credential_request(ask(team, &agent, None))
            .await
            .expect("hostless again"),
        CredentialRequestOpened::Existing(existing) if existing.id == hostless.id
    ));

    // The partial unique index refuses a second open row for the same ask.
    let duplicate = sqlx::query!(
        "INSERT INTO password_agent_credential_requests(id,team_id,agent_user_id,channel_id,need,host,purpose,addressed_to,status,wake_id,expires_at)
        VALUES($1,$2,$3,$4,'login',NULL,'p','{}','open',$5,now()+interval '1 hour')",
        Uuid::now_v7(),
        team.0,
        agent.as_ref(),
        CHANNEL,
        Uuid::now_v7()
    )
    .execute(&pool)
    .await;
    assert!(duplicate.is_err());

    // Past its expiry the open request is marked expired before a new one.
    sqlx::query!(
        "UPDATE password_agent_credential_requests SET expires_at=now()-interval '1 second' WHERE id=$1",
        first.id
    )
    .execute(&pool)
    .await
    .expect("lapse");
    let read = repository
        .credential_request(team, first.id)
        .await
        .expect("read")
        .expect("present");
    assert_eq!(read.status_at(Utc::now()), CredentialRequestStatus::Expired);
    let CredentialRequestOpened::Created(replacement) = repository
        .open_credential_request(ask(team, &agent, Some("example.test")))
        .await
        .expect("replace")
    else {
        panic!("expected a replacement");
    };
    assert_ne!(replacement.id, first.id);
    assert_eq!(status(&pool, first.id).await, "expired");

    let strict = NewCredentialRequest {
        limits: RequestLimits {
            max_new_requests: 3,
            ..LIMITS
        },
        ..ask(team, &agent, Some("other.example.test"))
    };
    assert!(matches!(
        repository
            .open_credential_request(strict)
            .await
            .expect("limited"),
        CredentialRequestOpened::RetryAt(_)
    ));

    let events = repository
        .undelivered_credential_request_events()
        .await
        .expect("events");
    assert_eq!(events.len(), 3);
    assert!(
        events
            .iter()
            .all(|event| event.kind == CredentialRequestEventKind::Created)
    );
    repository
        .credential_request_event_delivered(events[0].id)
        .await
        .expect("delivered");
    repository
        .defer_credential_request_event(events[1].id)
        .await
        .expect("deferred");
    let due = repository
        .undelivered_credential_request_events()
        .await
        .expect("due");
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].id, events[2].id);
    // Another team never reads it.
    assert!(
        repository
            .credential_request(TeamId(Uuid::now_v7()), first.id)
            .await
            .expect("other team")
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_answer_commits_with_its_grant_audit_and_event_once(pool: PgPool) {
    let (repository, owner, record) = folder_fixture(pool.clone()).await;
    let team = record.metadata.team_id;
    let agent = agent_account(&pool).await;
    let CredentialRequestOpened::Created(request) = repository
        .open_credential_request(ask(team, &agent, None))
        .await
        .expect("open")
    else {
        panic!("expected a new request");
    };
    let card = CardSettlement {
        team,
        request: request.id,
        channel: CHANNEL,
        settlement: Settlement::Answered,
        item: Some(record.metadata.id),
        answered_by: owner.user_id.clone(),
    };
    let mut granted = record.clone();
    granted.grants.push(Grant {
        kind: GranteeKind::Agent,
        id: agent.to_string(),
        permission: Permission::View,
    });
    let transition = AccessTransition {
        record: granted,
        agent: agent.clone(),
        approved: true,
        expected: Expected::PermissionRevision(0),
        request_status: None,
        permission_changed: true,
        reviewer: owner.user_id.clone(),
        action: AgentAction::AgentAccessApprove,
        card: Some(card.clone()),
    };
    let row = repository.transition(transition).await.expect("answer");
    assert!(row.approved);
    assert_eq!(status(&pool, request.id).await, "answered");
    let audit = sqlx::query!(
        "SELECT user_id,source,channel_id FROM password_activity WHERE team_id=$1 AND item_id=$2 AND action='agent_access_approve'",
        team.0,
        record.metadata.id.0
    )
    .fetch_one(&pool)
    .await
    .expect("audit");
    assert_eq!(audit.user_id, owner.user_id.as_ref());
    assert_eq!(audit.source.as_deref(), Some("channel_card"));
    assert_eq!(audit.channel_id, Some(CHANNEL));

    // Settled once: a second settlement, and a transition carrying it, conflict
    // and change nothing.
    assert!(matches!(
        repository.settle_credential_request(&card).await,
        Err(Error::Conflict)
    ));
    let current = repository
        .get(team, record.metadata.id)
        .await
        .expect("item");
    let retried = repository
        .transition(AccessTransition {
            record: current.clone(),
            agent: agent.clone(),
            approved: true,
            expected: Expected::PermissionRevision(row.permission_revision),
            request_status: None,
            permission_changed: true,
            reviewer: owner.user_id.clone(),
            action: AgentAction::AgentAccessApprove,
            card: Some(card),
        })
        .await;
    assert!(matches!(retried, Err(Error::Conflict)));
    let unchanged = repository
        .get(team, record.metadata.id)
        .await
        .expect("item");
    assert_eq!(unchanged.revision, current.revision);
    let answered = repository
        .undelivered_credential_request_events()
        .await
        .expect("events")
        .into_iter()
        .filter(|event| event.kind == CredentialRequestEventKind::Answered)
        .collect::<Vec<_>>();
    assert_eq!(answered.len(), 1);
    assert_eq!(answered[0].request.item, Some(record.metadata.id));
    assert_eq!(
        answered[0].request.status,
        CredentialRequestStatus::Answered
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_reviewed_answer_records_the_access_request_and_expired_cards_refuse(pool: PgPool) {
    let (repository, owner, record) = folder_fixture(pool.clone()).await;
    let team = record.metadata.team_id;
    let agent = agent_account(&pool).await;
    let CredentialRequestOpened::Created(request) = repository
        .open_credential_request(ask(team, &agent, None))
        .await
        .expect("open")
    else {
        panic!("expected a new request");
    };
    let access_request = Uuid::now_v7();
    let outcome = repository
        .request(NewRequest {
            team,
            item: record.metadata.id,
            agent: agent.clone(),
            wake: request.wake,
            permission: Permission::View,
            human_creator: Some(owner.user_id.clone()),
            request_id: access_request,
            item_name: record.metadata.name.clone(),
            limits: LIMITS,
            card: Some(CardSettlement {
                team,
                request: request.id,
                channel: CHANNEL,
                settlement: Settlement::PendingReview,
                item: Some(record.metadata.id),
                answered_by: owner.user_id.clone(),
            }),
        })
        .await
        .expect("request");
    let RequestOutcome::Created(row) = outcome else {
        panic!("expected a new access request");
    };
    assert_eq!(
        row.request.map(|pending| (pending.id, pending.status)),
        Some((access_request, StoredRequestStatus::Pending))
    );
    let stored = repository
        .credential_request(team, request.id)
        .await
        .expect("read")
        .expect("present");
    assert_eq!(stored.status, CredentialRequestStatus::PendingReview);
    assert_eq!(stored.access_request, Some(access_request));
    let audit = sqlx::query!(
        "SELECT user_id,agent_user_id,source FROM password_activity WHERE team_id=$1 AND id=$2",
        team.0,
        access_request
    )
    .fetch_one(&pool)
    .await
    .expect("audit");
    assert_eq!(audit.user_id, owner.user_id.as_ref());
    assert_eq!(audit.agent_user_id.as_deref(), Some(agent.as_ref()));
    assert_eq!(audit.source.as_deref(), Some("channel_card"));

    // An expired card refuses an answer, and its request commits nothing.
    let CredentialRequestOpened::Created(lapsing) = repository
        .open_credential_request(ask(team, &agent, Some("lapsing.example.test")))
        .await
        .expect("open")
    else {
        panic!("expected a new request");
    };
    sqlx::query!(
        "UPDATE password_agent_credential_requests SET expires_at=now()-interval '1 second' WHERE id=$1",
        lapsing.id
    )
    .execute(&pool)
    .await
    .expect("lapse");
    let declined = repository
        .settle_credential_request(&CardSettlement {
            team,
            request: lapsing.id,
            channel: CHANNEL,
            settlement: Settlement::Declined,
            item: None,
            answered_by: owner.user_id.clone(),
        })
        .await;
    assert!(matches!(declined, Err(Error::Conflict)));
    assert_eq!(status(&pool, lapsing.id).await, "open");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_card_awaiting_review_settles_with_the_review(pool: PgPool) {
    let (repository, owner, record) = folder_fixture(pool.clone()).await;
    let team = record.metadata.team_id;
    let agent = agent_account(&pool).await;
    for (host, approve) in [
        ("approved.example.test", true),
        ("denied.example.test", false),
    ] {
        let CredentialRequestOpened::Created(request) = repository
            .open_credential_request(ask(team, &agent, Some(host)))
            .await
            .expect("open")
        else {
            panic!("expected a new request");
        };
        let current = repository
            .get(team, record.metadata.id)
            .await
            .expect("item");
        let RequestOutcome::Created(row) = repository
            .request(NewRequest {
                team,
                item: record.metadata.id,
                agent: agent.clone(),
                wake: request.wake,
                permission: Permission::View,
                human_creator: Some(owner.user_id.clone()),
                request_id: Uuid::now_v7(),
                item_name: current.metadata.name.clone(),
                limits: LIMITS,
                card: Some(CardSettlement {
                    team,
                    request: request.id,
                    channel: CHANNEL,
                    settlement: Settlement::PendingReview,
                    item: Some(record.metadata.id),
                    answered_by: owner.user_id.clone(),
                }),
            })
            .await
            .expect("request")
        else {
            panic!("expected a new access request");
        };
        let pending = row.request.expect("pending");
        let mut reviewed = current.clone();
        if approve {
            reviewed.grants.push(Grant {
                kind: GranteeKind::Agent,
                id: agent.to_string(),
                permission: Permission::View,
            });
        }
        repository
            .transition(AccessTransition {
                record: reviewed,
                agent: agent.clone(),
                approved: approve,
                expected: Expected::Request {
                    id: pending.id,
                    revision: pending.revision,
                },
                request_status: Some(if approve {
                    StoredRequestStatus::Approved
                } else {
                    StoredRequestStatus::Denied
                }),
                permission_changed: approve,
                reviewer: owner.user_id.clone(),
                action: if approve {
                    AgentAction::AgentAccessApprove
                } else {
                    AgentAction::AgentAccessDeny
                },
                card: None,
            })
            .await
            .expect("review");
        let settled = repository
            .credential_request(team, request.id)
            .await
            .expect("read")
            .expect("present");
        assert_eq!(settled.access_request, None);
        if approve {
            assert_eq!(settled.status, CredentialRequestStatus::Answered);
            assert_eq!(settled.item, Some(record.metadata.id));
        } else {
            assert_eq!(settled.status, CredentialRequestStatus::Declined);
            assert_eq!(settled.item, None);
        }
        let answered = repository
            .undelivered_credential_request_events()
            .await
            .expect("events")
            .into_iter()
            .filter(|event| {
                event.request.id == request.id && event.kind == CredentialRequestEventKind::Answered
            })
            .count();
        // Once when it went to review, once when the review settled it.
        assert_eq!(answered, 2);
        // A denied agent's next request waits out the cooldown; clear it.
        sqlx::query!(
            "DELETE FROM password_agent_access WHERE team_id=$1 AND agent_user_id=$2",
            team.0,
            agent.as_ref()
        )
        .execute(&pool)
        .await
        .expect("reset");
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_answers_settle_a_card_once(pool: PgPool) {
    let (repository, owner, record) = folder_fixture(pool.clone()).await;
    let team = record.metadata.team_id;
    let agent = agent_account(&pool).await;
    let CredentialRequestOpened::Created(request) = repository
        .open_credential_request(ask(team, &agent, None))
        .await
        .expect("open")
    else {
        panic!("expected a new request");
    };
    let settle = |settlement, item| CardSettlement {
        team,
        request: request.id,
        channel: CHANNEL,
        settlement,
        item,
        answered_by: owner.user_id.clone(),
    };
    let answering = settle(Settlement::Answered, Some(record.metadata.id));
    let declining = settle(Settlement::Declined, None);
    let (answered, declined) = tokio::join!(
        repository.settle_credential_request(&answering),
        repository.settle_credential_request(&declining)
    );
    assert!(
        answered.is_ok() != declined.is_ok(),
        "exactly one settles: {answered:?} / {declined:?}"
    );
    let loser = if answered.is_ok() { declined } else { answered };
    assert!(matches!(loser, Err(Error::Conflict)));
    let events = repository
        .undelivered_credential_request_events()
        .await
        .expect("events")
        .into_iter()
        .filter(|event| event.kind == CredentialRequestEventKind::Answered)
        .count();
    assert_eq!(events, 1);
}
