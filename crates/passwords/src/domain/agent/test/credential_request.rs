//! Credential requests: an agent asks in a channel; a person answers with an
//! item, granting at once when they may manage it or opening a reviewed request
//! when they are the agent's responsible human.
use super::*;
use crate::domain::agent::{
    credential_request::{
        AnswerCredentialRequest, CredentialNeed, CredentialRequestBody, CredentialRequestStatus,
    },
    ports::{CredentialRequestEventKind, CredentialRequestRepository},
    service::credential_request::CredentialRequested,
};

const CHANNEL: Uuid = Uuid::from_u128(0xc4a);
const STRANGER: &str = "macro|stranger@example.test";
const SECRET: &str = "never-in-a-request-7f3e";

fn in_channel(vault: &Vault, users: &[&str]) {
    vault.channels.participants.lock().unwrap().insert(
        CHANNEL,
        users.iter().map(|user| (*user).to_owned()).collect(),
    );
}

fn ask(host: Option<&str>) -> Result<CredentialRequestBody, AgentError> {
    serde_json::from_value(serde_json::json!({
        "channelId": CHANNEL,
        "need": "login",
        "host": host,
        "purpose": "Sign in to the billing portal to download invoices",
    }))
    .map_err(|_| AgentError::Invalid)
}

fn created(
    requested: CredentialRequested,
) -> crate::domain::agent::credential_request::AgentCredentialRequestState {
    match requested {
        CredentialRequested::Created(state) => state,
        CredentialRequested::Existing(_) => panic!("expected a new request"),
    }
}

fn actor(id: &str) -> Actor {
    Actor { user_id: user(id) }
}

fn answer(item: ItemId) -> Result<AnswerCredentialRequest, AgentError> {
    Ok(AnswerCredentialRequest { item_id: item })
}

/// A team-shared login created by the administrator; the agent's responsible
/// human may see it but not manage it.
fn shared_login(vault: &Vault, id: u128) -> ItemId {
    insert(
        vault,
        id,
        ADMIN,
        ItemKind::Login,
        vec![team_edit()],
        values("billing@example.test", SECRET),
    )
}

async fn open_request(vault: &Vault) -> Uuid {
    in_channel(vault, &[AGENT, HUMAN, ADMIN, STRANGER]);
    created(
        vault
            .service
            .request_credential(call(), ask(Some("Billing.Example.test")))
            .await
            .unwrap(),
    )
    .request_id
}

#[tokio::test]
async fn asking_creates_one_open_request_per_channel_need_and_host() {
    let vault = vault();
    in_channel(&vault, &[AGENT, HUMAN]);
    let first = created(
        vault
            .service
            .request_credential(call(), ask(Some("billing.example.test")))
            .await
            .unwrap(),
    );
    assert_eq!(first.status, CredentialRequestStatus::Open);
    assert!(first.item.is_none());
    let CredentialRequested::Existing(again) = vault
        .service
        .request_credential(call(), ask(Some("BILLING.example.test")))
        .await
        .unwrap()
    else {
        panic!("expected the open request");
    };
    assert_eq!(again.request_id, first.request_id);
    let other_host = created(
        vault
            .service
            .request_credential(call(), ask(None))
            .await
            .unwrap(),
    );
    assert_ne!(other_host.request_id, first.request_id);

    let stored = vault.agents.credential_requests.lock().unwrap()[&first.request_id].clone();
    // The agent's responsible human is asked by default; the host is normalized.
    assert_eq!(stored.addressed_to, vec![user(HUMAN)]);
    assert_eq!(stored.host.as_deref(), Some("billing.example.test"));
    assert_eq!(stored.need, CredentialNeed::Login);
    let lifetime = stored.expires_at - stored.created_at;
    assert!((lifetime - TimeDelta::hours(24)).num_seconds().abs() < 5);
    let events = vault.agents.request_events.lock().unwrap().clone();
    assert_eq!(events.len(), 2);
    assert!(
        events
            .iter()
            .all(|event| event.kind == CredentialRequestEventKind::Created)
    );
}

#[tokio::test]
async fn an_agent_asks_only_in_its_channels_and_only_people_there() {
    let vault = vault();
    in_channel(&vault, &[HUMAN]);
    let outside = vault.service.request_credential(call(), ask(None)).await;
    assert!(matches!(outside, Err(AgentError::NotFound)));

    in_channel(&vault, &[AGENT, HUMAN]);
    let named = |people: Vec<&str>| {
        serde_json::from_value::<CredentialRequestBody>(serde_json::json!({
            "channelId": CHANNEL,
            "need": "api_key",
            "purpose": "Call the reporting API",
            "addressedTo": people,
        }))
        .map_err(|_| AgentError::Invalid)
    };
    let absent = vault
        .service
        .request_credential(call(), named(vec![HUMAN, STRANGER]))
        .await;
    assert!(matches!(absent, Err(AgentError::Invalid)));
    assert!(
        vault
            .service
            .request_credential(call(), named(vec![HUMAN]))
            .await
            .is_ok()
    );
    assert!(vault.agents.request_events.lock().unwrap().len() == 1);
}

#[tokio::test]
async fn request_text_is_bounded() {
    let vault = vault();
    in_channel(&vault, &[AGENT, HUMAN]);
    let body = |host: &str, purpose: String| {
        serde_json::from_value::<CredentialRequestBody>(serde_json::json!({
            "channelId": CHANNEL,
            "need": "card",
            "host": host,
            "purpose": purpose,
        }))
        .map_err(|_| AgentError::Invalid)
    };
    for (host, purpose) in [
        ("example.test", String::new()),
        ("example.test", "x".repeat(501)),
        ("", "Pay the invoice".into()),
        ("two words", "Pay the invoice".into()),
        (&"h".repeat(254), "Pay the invoice".into()),
    ] {
        let refused = vault
            .service
            .request_credential(call(), body(host, purpose))
            .await;
        assert!(matches!(refused, Err(AgentError::Invalid)));
    }
    assert!(
        vault
            .service
            .request_credential(call(), body("example.test", "é".repeat(500)))
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn an_expired_request_reads_expired_and_a_new_ask_replaces_it() {
    let vault = vault();
    let request = open_request(&vault).await;
    vault
        .agents
        .credential_requests
        .lock()
        .unwrap()
        .get_mut(&request)
        .unwrap()
        .expires_at = Utc::now() - TimeDelta::seconds(1);
    let state = vault
        .service
        .credential_request_state(call(), request)
        .await
        .unwrap();
    assert_eq!(state.status, CredentialRequestStatus::Expired);
    let view = vault
        .service
        .credential_request_view(&actor(HUMAN), TEAM, request)
        .await
        .unwrap();
    assert_eq!(view.status, CredentialRequestStatus::Expired);
    assert!(!view.can_answer);
    let item = shared_login(&vault, 1);
    let late = vault
        .service
        .answer_credential_request(&actor(ADMIN), TEAM, request, answer(item))
        .await;
    assert!(matches!(late, Err(AgentError::Conflict)));

    let replacement = created(
        vault
            .service
            .request_credential(call(), ask(Some("billing.example.test")))
            .await
            .unwrap(),
    );
    assert_ne!(replacement.request_id, request);
    let stored = vault.agents.credential_requests.lock().unwrap()[&request].clone();
    assert_eq!(stored.status, CredentialRequestStatus::Expired);
}

#[tokio::test]
async fn new_asks_are_rate_limited_per_agent_and_team() {
    let vault = vault();
    in_channel(&vault, &[AGENT, HUMAN]);
    for index in 0..20 {
        let host = format!("site{index}.example.test");
        vault
            .service
            .request_credential(call(), ask(Some(&host)))
            .await
            .unwrap();
    }
    let limited = vault
        .service
        .request_credential(call(), ask(Some("one-more.example.test")))
        .await;
    let Err(AgentError::RateLimited { retry_after_ms }) = limited else {
        panic!("expected a rate limit");
    };
    assert!(retry_after_ms > 3_500_000 && retry_after_ms <= 3_600_001);
    // The open request for an earlier ask is still returned.
    assert!(matches!(
        vault
            .service
            .request_credential(call(), ask(Some("site0.example.test")))
            .await,
        Ok(CredentialRequested::Existing(_))
    ));
}

#[tokio::test]
async fn a_manager_answers_in_one_step_and_the_agent_can_use_the_item() {
    let vault = vault();
    let request = open_request(&vault).await;
    let item = shared_login(&vault, 1);
    let view = vault
        .service
        .answer_credential_request(&actor(ADMIN), TEAM, request, answer(item))
        .await
        .unwrap();
    assert_eq!(view.status, CredentialRequestStatus::Answered);
    assert_eq!(view.item_id, Some(item));
    assert_eq!(
        view.answered_by
            .as_ref()
            .map(ToString::to_string)
            .as_deref(),
        Some(ADMIN)
    );
    assert!(!view.can_answer);

    let record = vault.items.records.lock().unwrap()[&item.0].clone();
    assert!(record.grants.iter().any(|grant| {
        matches!(grant.kind, GranteeKind::Agent)
            && grant.id == AGENT
            && grant.permission == Permission::View
    }));
    let state = vault
        .service
        .credential_request_state(call(), request)
        .await
        .unwrap();
    assert_eq!(state.status, CredentialRequestStatus::Answered);
    let answered = state.item.expect("answered item");
    assert_eq!(
        (answered.team_id, answered.item_id, answered.version),
        (TEAM, item, 1)
    );
    assert!(matches!(
        vault
            .service
            .request_access(
                call(),
                item,
                Ok(AccessRequestBody {
                    permission: Permission::View
                })
            )
            .await,
        Ok(Requested::Usable(_))
    ));
    let disclosed = vault
        .service
        .disclose(call(), item, disclose_password())
        .await
        .unwrap();
    assert_eq!(disclosed.value.0, SECRET);

    let audit = vault
        .agents
        .audits
        .lock()
        .unwrap()
        .iter()
        .find(|audit| audit.action == AgentAction::AgentAccessApprove)
        .cloned()
        .expect("approval audit");
    assert_eq!(audit.card_channel, Some(CHANNEL));
    assert_eq!(audit.actor.as_ref(), ADMIN);

    let events = vault.agents.request_events.lock().unwrap().clone();
    let answered_event = events
        .iter()
        .find(|event| event.kind == CredentialRequestEventKind::Answered)
        .expect("answered event");
    assert_eq!(answered_event.request.item, Some(item));
}

#[tokio::test]
async fn the_responsible_human_who_cannot_manage_opens_a_reviewed_request() {
    let vault = vault();
    let request = open_request(&vault).await;
    let item = shared_login(&vault, 1);
    let view = vault
        .service
        .answer_credential_request(&actor(HUMAN), TEAM, request, answer(item))
        .await
        .unwrap();
    assert_eq!(view.status, CredentialRequestStatus::PendingReview);
    assert_eq!(view.item_id, Some(item));

    let row = vault.agents.rows.lock().unwrap()[&(item.0, AGENT.to_owned())].clone();
    let pending = row.request.expect("a vault request for the agent");
    assert_eq!(pending.status, StoredRequestStatus::Pending);
    assert!(!row.approved);
    let stored = vault.agents.credential_requests.lock().unwrap()[&request].clone();
    assert_eq!(stored.access_request, Some(pending.id));
    // Reviewers get the existing inbox notification.
    let access_events = vault.agents.events.lock().unwrap().clone();
    assert_eq!(access_events.len(), 1);
    assert!(
        access_events[0]
            .reviewers
            .iter()
            .any(|reviewer| reviewer.as_ref() == ADMIN)
    );
    let audit = vault
        .agents
        .audits
        .lock()
        .unwrap()
        .iter()
        .find(|audit| audit.action == AgentAction::AgentAccessRequest)
        .cloned()
        .unwrap();
    assert_eq!(audit.actor.as_ref(), HUMAN);
    assert_eq!(audit.card_channel, Some(CHANNEL));
    // The agent cannot use it until a reviewer approves.
    assert!(matches!(
        vault
            .service
            .disclose(call(), item, disclose_password())
            .await,
        Err(AgentError::Pending)
    ));
    let state = vault
        .service
        .credential_request_state(call(), request)
        .await
        .unwrap();
    assert_eq!(state.status, CredentialRequestStatus::PendingReview);
}

#[tokio::test]
async fn another_member_who_cannot_manage_the_item_is_refused() {
    let vault = vault();
    vault
        .items
        .memberships
        .lock()
        .unwrap()
        .insert(STRANGER.into(), vec![TEAM]);
    let request = open_request(&vault).await;
    let item = shared_login(&vault, 1);
    // With no item of their own to answer with, they can't answer it.
    let view = vault
        .service
        .credential_request_view(&actor(STRANGER), TEAM, request)
        .await
        .unwrap();
    assert!(!view.can_answer);
    let refused = vault
        .service
        .answer_credential_request(&actor(STRANGER), TEAM, request, answer(item))
        .await;
    assert!(matches!(refused, Err(AgentError::Forbidden)));
    let stored = vault.agents.credential_requests.lock().unwrap()[&request].clone();
    assert_eq!(stored.status, CredentialRequestStatus::Open);
    assert!(vault.agents.rows.lock().unwrap().is_empty());
    // An item they created is theirs to give.
    let own = insert(
        &vault,
        2,
        STRANGER,
        ItemKind::Login,
        vec![team_edit()],
        values("u", "p"),
    );
    assert!(
        vault
            .service
            .credential_request_view(&actor(STRANGER), TEAM, request)
            .await
            .unwrap()
            .can_answer
    );
    let view = vault
        .service
        .answer_credential_request(&actor(STRANGER), TEAM, request, answer(own))
        .await
        .unwrap();
    assert_eq!(view.status, CredentialRequestStatus::Answered);
}

#[tokio::test]
async fn a_non_member_sees_nothing() {
    let vault = vault();
    let request = open_request(&vault).await;
    let outsider = vault
        .service
        .credential_request_view(&actor(STRANGER), TEAM, request)
        .await;
    assert!(matches!(outsider, Err(AgentError::NotFound)));
    let declined = vault
        .service
        .decline_credential_request(&actor(STRANGER), TEAM, request)
        .await;
    assert!(matches!(declined, Err(AgentError::NotFound)));
}

#[tokio::test]
async fn declining_settles_once_and_blocks_answers() {
    let vault = vault();
    let request = open_request(&vault).await;
    let declined = vault
        .service
        .decline_credential_request(&actor(HUMAN), TEAM, request)
        .await
        .unwrap();
    assert_eq!(declined.status, CredentialRequestStatus::Declined);
    assert!(declined.item_id.is_none());
    let again = vault
        .service
        .decline_credential_request(&actor(ADMIN), TEAM, request)
        .await
        .unwrap();
    assert_eq!(
        again
            .answered_by
            .as_ref()
            .map(ToString::to_string)
            .as_deref(),
        Some(HUMAN)
    );
    let item = shared_login(&vault, 1);
    let late = vault
        .service
        .answer_credential_request(&actor(ADMIN), TEAM, request, answer(item))
        .await;
    assert!(matches!(late, Err(AgentError::Conflict)));
    let answered = vault
        .agents
        .request_events
        .lock()
        .unwrap()
        .iter()
        .filter(|event| event.kind == CredentialRequestEventKind::Answered)
        .count();
    assert_eq!(answered, 1);
    assert_eq!(
        vault
            .service
            .credential_request_state(call(), request)
            .await
            .unwrap()
            .status,
        CredentialRequestStatus::Declined
    );
}

#[tokio::test]
async fn answering_again_with_the_same_item_is_idempotent_and_another_conflicts() {
    let vault = vault();
    let request = open_request(&vault).await;
    let item = shared_login(&vault, 1);
    let other = shared_login(&vault, 2);
    vault
        .service
        .answer_credential_request(&actor(ADMIN), TEAM, request, answer(item))
        .await
        .unwrap();
    let revision = vault.items.records.lock().unwrap()[&item.0].revision;
    let again = vault
        .service
        .answer_credential_request(&actor(ADMIN), TEAM, request, answer(item))
        .await
        .unwrap();
    assert_eq!(again.status, CredentialRequestStatus::Answered);
    assert_eq!(
        vault.items.records.lock().unwrap()[&item.0].revision,
        revision
    );
    let different = vault
        .service
        .answer_credential_request(&actor(ADMIN), TEAM, request, answer(other))
        .await;
    assert!(matches!(different, Err(AgentError::Conflict)));
    assert_eq!(
        vault
            .agents
            .request_events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.kind == CredentialRequestEventKind::Answered)
            .count(),
        1
    );
}

#[tokio::test]
async fn an_item_of_another_team_is_refused() {
    let vault = vault();
    let request = open_request(&vault).await;
    let item = shared_login(&vault, 1);
    let other_team = TeamId(Uuid::from_u128(0x0e));
    vault
        .items
        .records
        .lock()
        .unwrap()
        .get_mut(&item.0)
        .unwrap()
        .metadata
        .team_id = other_team;
    let refused = vault
        .service
        .answer_credential_request(&actor(ADMIN), TEAM, request, answer(item))
        .await;
    assert!(matches!(refused, Err(AgentError::NotFound)));
    assert!(vault.agents.rows.lock().unwrap().is_empty());
}

#[tokio::test]
async fn only_the_asking_agent_reads_its_request() {
    let vault = vault();
    let request = open_request(&vault).await;
    vault
        .agents
        .credential_requests
        .lock()
        .unwrap()
        .get_mut(&request)
        .unwrap()
        .agent = user("macro|other-agent@example.test");
    let foreign = vault
        .service
        .credential_request_state(call(), request)
        .await;
    assert!(matches!(foreign, Err(AgentError::NotFound)));
    let missing = vault
        .service
        .credential_request_state(call(), Uuid::now_v7())
        .await;
    assert!(matches!(missing, Err(AgentError::NotFound)));
}

#[tokio::test]
async fn delivery_sends_every_fact_once_and_never_a_value() {
    let vault = vault();
    let request = open_request(&vault).await;
    let item = shared_login(&vault, 1);
    vault
        .service
        .answer_credential_request(&actor(ADMIN), TEAM, request, answer(item))
        .await
        .unwrap();
    vault
        .service
        .disclose(call(), item, disclose_password())
        .await
        .unwrap();
    assert_eq!(
        vault
            .service
            .deliver_credential_request_events()
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        vault
            .service
            .deliver_credential_request_events()
            .await
            .unwrap(),
        0
    );
    let facts = vault.sink.request_facts.lock().unwrap().clone();
    assert_eq!(
        facts.iter().map(|fact| fact.kind).collect::<Vec<_>>(),
        vec![
            CredentialRequestEventKind::Created,
            CredentialRequestEventKind::Answered
        ]
    );
    let recorded = format!(
        "{facts:?}{:?}{:?}",
        vault.agents.audits.lock().unwrap(),
        vault.agents.credential_requests.lock().unwrap()
    );
    assert!(!recorded.contains(SECRET));
}

#[tokio::test]
async fn a_failed_delivery_is_deferred() {
    let vault = vault();
    open_request(&vault).await;
    let event = vault.agents.request_events.lock().unwrap()[0].id;
    vault.sink.failing.lock().unwrap().push(event);
    assert_eq!(
        vault
            .service
            .deliver_credential_request_events()
            .await
            .unwrap(),
        0
    );
    assert_eq!(*vault.agents.deferred.lock().unwrap(), vec![event]);
    assert!(
        vault
            .agents
            .undelivered_credential_request_events()
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_member_outside_the_channel_learns_nothing_of_its_request() {
    let vault = vault();
    vault
        .items
        .memberships
        .lock()
        .unwrap()
        .insert(STRANGER.into(), vec![TEAM]);
    let request = open_request(&vault).await;
    // They were in the channel when it was asked, and left.
    in_channel(&vault, &[AGENT, HUMAN, ADMIN]);
    let item = shared_login(&vault, 1);
    assert!(matches!(
        vault
            .service
            .credential_request_view(&actor(STRANGER), TEAM, request)
            .await,
        Err(AgentError::NotFound)
    ));
    assert!(matches!(
        vault
            .service
            .decline_credential_request(&actor(STRANGER), TEAM, request)
            .await,
        Err(AgentError::NotFound)
    ));
    // Even a team administrator answers only from inside the channel.
    in_channel(&vault, &[AGENT, HUMAN]);
    assert!(matches!(
        vault
            .service
            .answer_credential_request(&actor(ADMIN), TEAM, request, answer(item))
            .await,
        Err(AgentError::NotFound)
    ));
    let stored = vault.agents.credential_requests.lock().unwrap()[&request].clone();
    assert_eq!(stored.status, CredentialRequestStatus::Open);
}

#[tokio::test]
async fn an_agent_cannot_ask_in_another_teams_channel() {
    let vault = vault();
    in_channel(&vault, &[AGENT, HUMAN]);
    vault
        .channels
        .teams
        .lock()
        .unwrap()
        .insert(CHANNEL, TeamId(Uuid::from_u128(0x07e4)));
    assert!(matches!(
        vault.service.request_credential(call(), ask(None)).await,
        Err(AgentError::NotFound)
    ));
    assert!(vault.agents.credential_requests.lock().unwrap().is_empty());
    // Its own team's channel is fine.
    vault.channels.teams.lock().unwrap().insert(CHANNEL, TEAM);
    created(
        vault
            .service
            .request_credential(call(), ask(None))
            .await
            .unwrap(),
    );
}

#[tokio::test]
async fn a_card_awaiting_review_follows_the_review() {
    for approve in [true, false] {
        let vault = vault();
        let request = open_request(&vault).await;
        let item = shared_login(&vault, 1);
        vault
            .service
            .answer_credential_request(&actor(HUMAN), TEAM, request, answer(item))
            .await
            .unwrap();
        let pending = vault.agents.rows.lock().unwrap()[&(item.0, AGENT.to_owned())]
            .request
            .clone()
            .expect("the vault request");
        let body = if approve {
            ResolveRequest::Approve {
                revision: pending.revision,
                permission: Permission::View,
            }
        } else {
            ResolveRequest::Deny {
                revision: pending.revision,
            }
        };
        vault
            .service
            .resolve(&actor(ADMIN), TEAM, item, pending.id, Ok(body))
            .await
            .unwrap();

        let view = vault
            .service
            .credential_request_view(&actor(HUMAN), TEAM, request)
            .await
            .unwrap();
        let state = vault
            .service
            .credential_request_state(call(), request)
            .await
            .unwrap();
        let stored = vault.agents.credential_requests.lock().unwrap()[&request].clone();
        assert_eq!(stored.access_request, None);
        if approve {
            assert_eq!(view.status, CredentialRequestStatus::Answered);
            assert_eq!(state.item.map(|answered| answered.item_id), Some(item));
        } else {
            assert_eq!(view.status, CredentialRequestStatus::Declined);
            assert_eq!(view.item_id, None);
            assert!(state.item.is_none());
        }
        // The agent hears of it: answering, then the review.
        let answered = vault
            .agents
            .request_events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.kind == CredentialRequestEventKind::Answered)
            .count();
        assert_eq!(answered, 2);
    }
}

#[tokio::test]
async fn the_agent_sees_the_item_only_once_the_answer_stands() {
    let vault = vault();
    let request = open_request(&vault).await;
    let item = shared_login(&vault, 1);
    vault
        .service
        .answer_credential_request(&actor(HUMAN), TEAM, request, answer(item))
        .await
        .unwrap();
    let state = vault
        .service
        .credential_request_state(call(), request)
        .await
        .unwrap();
    assert_eq!(state.status, CredentialRequestStatus::PendingReview);
    assert!(state.item.is_none());
}

#[tokio::test]
async fn an_answer_publishes_the_agents_access_change() {
    let vault = vault();
    let request = open_request(&vault).await;
    let item = shared_login(&vault, 1);
    vault
        .service
        .answer_credential_request(&actor(HUMAN), TEAM, request, answer(item))
        .await
        .unwrap();
    let pending = vault.agents.rows.lock().unwrap()[&(item.0, AGENT.to_owned())]
        .request
        .clone()
        .expect("the vault request");
    let reviewed = matches!(
        vault.changes.0.lock().unwrap().as_slice(),
        [VaultChange::AgentAccess { team, item: changed, request: Some(id) }]
            if *team == TEAM && *changed == item && *id == pending.id
    );
    assert!(reviewed);

    let vault = self::vault();
    let request = open_request(&vault).await;
    let item = shared_login(&vault, 1);
    vault
        .service
        .answer_credential_request(&actor(ADMIN), TEAM, request, answer(item))
        .await
        .unwrap();
    let granted = matches!(
        vault.changes.0.lock().unwrap().as_slice(),
        [VaultChange::AgentAccess { team, item: changed, request: None }]
            if *team == TEAM && *changed == item
    );
    assert!(granted);
}

#[tokio::test]
async fn the_responsible_human_answers_with_a_usable_item_only_as_a_participant() {
    // Already usable by the agent: answering grants nothing, yet a member who
    // neither manages the item nor is responsible for the agent is refused.
    let vault = vault();
    vault
        .items
        .memberships
        .lock()
        .unwrap()
        .insert(STRANGER.into(), vec![TEAM]);
    let request = open_request(&vault).await;
    let item = shared_login(&vault, 1);
    let other = open_request_for_another_host(&vault).await;
    vault
        .service
        .answer_credential_request(&actor(ADMIN), TEAM, other, answer(item))
        .await
        .unwrap();
    assert!(matches!(
        vault
            .service
            .answer_credential_request(&actor(STRANGER), TEAM, request, answer(item))
            .await,
        Err(AgentError::Forbidden)
    ));
    let view = vault
        .service
        .answer_credential_request(&actor(HUMAN), TEAM, request, answer(item))
        .await
        .unwrap();
    assert_eq!(view.status, CredentialRequestStatus::Answered);
}

async fn open_request_for_another_host(vault: &Vault) -> Uuid {
    created(
        vault
            .service
            .request_credential(call(), ask(Some("other.example.test")))
            .await
            .unwrap(),
    )
    .request_id
}
