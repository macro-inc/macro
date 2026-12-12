use super::{
    service::{AgentCall, Requested, SearchQuery, Written},
    *,
};
use crate::{agent::ports::AgentRepository, models::*, ports::SecretProvider};
use chrono::{DateTime, TimeDelta, Utc};
use std::sync::{Arc, Mutex, atomic::Ordering};

mod credential;
mod credential_request;
mod totp_window;

use crate::test_support::agent_vault::*;

fn call() -> AgentCall {
    AgentCall {
        key_user: user(AGENT),
        team: TEAM,
        wake: Some(Uuid::now_v7().to_string()),
        run: None,
    }
}

/// A committed item created by `creator` with the given grants and values.
fn insert(
    vault: &Vault,
    id: u128,
    creator: &str,
    kind: ItemKind,
    grants: Vec<Grant>,
    values: SecretValues,
) -> ItemId {
    let now = Utc::now();
    let item = ItemId(Uuid::from_u128(id));
    vault.items.records.lock().unwrap().insert(
        item.0,
        Record {
            user_id: user(creator),
            grants,
            deleting: false,
            revision: 1,
            totp_key_id: None,
            credential_use: None,
            metadata: ItemMetadata {
                id: item,
                team_id: TEAM,
                name: "Item".into(),
                kind,
                url: None,
                folder_id: None,
                favorite: false,
                version: 1,
                has_totp: false,
                shared: true,
                share_count: 0,
                created_at: now,
                updated_at: now,
                last_used_at: None,
            },
        },
    );
    vault
        .provider
        .stored
        .lock()
        .unwrap()
        .insert(item.0, (1, Uuid::now_v7(), values));
    item
}

fn values(username: &str, password: &str) -> SecretValues {
    SecretValues {
        username: SecretString(username.into()),
        password: SecretString(password.into()),
        notes: SecretString("notes ✓".into()),
        fields: vec![
            SecretField {
                label: "PIN".into(),
                value: SecretString("1".into()),
            },
            SecretField {
                label: "PIN".into(),
                value: SecretString("2".into()),
            },
        ],
    }
}

fn team_edit() -> Grant {
    Grant {
        kind: GranteeKind::Team,
        id: TEAM.0.to_string(),
        permission: Permission::Edit,
    }
}

fn agent_grant(permission: Permission) -> Grant {
    Grant {
        kind: GranteeKind::Agent,
        id: AGENT.into(),
        permission,
    }
}

fn disclose_password() -> Result<DiscloseRequest, AgentError> {
    serde_json::from_value(serde_json::json!({
        "selector": {"kind": "login", "field": "password"},
        "purpose": "copy",
    }))
    .map_err(|_| AgentError::Invalid)
}

#[tokio::test]
async fn owner_flags_off_is_not_found_before_provider_or_catalog() {
    let vault = vault();
    vault.availability.enabled.store(false, Ordering::SeqCst);
    vault.availability.configured.store(false, Ordering::SeqCst);
    let result = vault
        .service
        .disclose(call(), ItemId(Uuid::from_u128(1)), Err(AgentError::Invalid))
        .await;
    assert!(matches!(result, Err(AgentError::NotFound)));
    assert_eq!(*vault.availability.evaluated.lock().unwrap(), vec![HUMAN]);
    assert_eq!(vault.agents.calls.load(Ordering::SeqCst), 0);
    assert_eq!(vault.items.calls.load(Ordering::SeqCst), 0);
    assert_eq!(vault.provider.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn the_agent_is_admitted_under_its_owners_rollout_not_its_own() {
    let vault = vault();
    vault
        .availability
        .disabled_for
        .lock()
        .unwrap()
        .push(AGENT.to_owned());
    let result = vault
        .service
        .search(call(), SearchQuery::parse(None, None, None))
        .await;
    assert!(result.is_ok());
    assert_eq!(*vault.availability.evaluated.lock().unwrap(), vec![HUMAN]);
}

#[tokio::test]
async fn the_agent_is_not_found_when_only_its_own_flags_are_on() {
    let vault = vault();
    vault
        .availability
        .disabled_for
        .lock()
        .unwrap()
        .push(HUMAN.to_owned());
    let result = vault
        .service
        .search(call(), SearchQuery::parse(None, None, None))
        .await;
    assert!(matches!(result, Err(AgentError::NotFound)));
    assert_eq!(vault.agents.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn an_unknown_caller_is_not_found_without_evaluating_any_flags() {
    let vault = vault();
    *vault.directory.agent.lock().unwrap() = None;
    vault.availability.configured.store(false, Ordering::SeqCst);
    let result = vault
        .service
        .search(call(), SearchQuery::parse(None, None, None))
        .await;
    assert!(matches!(result, Err(AgentError::NotFound)));
    assert!(vault.availability.evaluated.lock().unwrap().is_empty());
    assert_eq!(vault.agents.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn directory_admits_only_an_enabled_live_agent_of_the_path_team() {
    for (enabled, live, team) in [
        (false, true, TEAM),
        (true, false, TEAM),
        (true, true, TeamId(Uuid::from_u128(0x99))),
    ] {
        let vault = vault();
        *vault.directory.agent.lock().unwrap() = Some(DirectoryAgent {
            agent_user_id: user(AGENT),
            team_id: team,
            owner_user_id: user(HUMAN),
            enabled,
            computer_live: live,
        });
        let result = vault
            .service
            .my_request(call(), ItemId(Uuid::from_u128(1)))
            .await;
        assert!(matches!(result, Err(AgentError::InvalidAgent)));
    }
}

#[tokio::test]
async fn wake_must_be_a_recent_uuid_v7() {
    let vault = vault();
    let old = Uuid::new_v7(uuid::Timestamp::from_unix(
        uuid::NoContext,
        u64::try_from((Utc::now() - TimeDelta::hours(25)).timestamp()).unwrap(),
        0,
    ));
    for wake in [
        None,
        Some(Uuid::from_u128(5).to_string()),
        Some(old.to_string()),
    ] {
        let result = vault
            .service
            .my_request(AgentCall { wake, ..call() }, ItemId(Uuid::from_u128(1)))
            .await;
        assert!(matches!(result, Err(AgentError::InvalidSessionAttribution)));
    }
}

#[tokio::test]
async fn admitted_without_provider_configuration_touches_no_catalog() {
    let vault = vault();
    vault.availability.configured.store(false, Ordering::SeqCst);
    let result = vault
        .service
        .request_access(call(), ItemId(Uuid::from_u128(1)), Err(AgentError::Invalid))
        .await;
    assert!(matches!(result, Err(AgentError::Unavailable)));
    assert_eq!(vault.agents.calls.load(Ordering::SeqCst), 0);
    assert_eq!(vault.items.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn created_item_is_usable_at_once_and_revoking_the_creator_grant_is_not_granted() {
    let vault = vault();
    let created = vault
        .service
        .create(
            call(),
            serde_json::from_value(serde_json::json!({
                "operationId": Uuid::now_v7(),
                "name": "Example",
                "secret": {"kind": "login", "password": "hunter2"},
            }))
            .map_err(|_| AgentError::Invalid),
        )
        .await
        .unwrap();
    let Written::Created(created) = created else {
        panic!("expected a new item");
    };
    assert_eq!(created.item.access.use_basis, Some(UseBasis::CreatorGrant));
    assert!(matches!(created.item.kind, ItemKind::Login));
    let item = created.item.id;
    let disclosed = vault
        .service
        .disclose(call(), item, disclose_password())
        .await
        .unwrap();
    assert_eq!(disclosed.value.0, "hunter2");
    let username = vault
        .service
        .disclose(
            call(),
            item,
            serde_json::from_value(serde_json::json!({
                "selector": {"kind": "login", "field": "username"},
                "purpose": "copy",
            }))
            .map_err(|_| AgentError::Invalid),
        )
        .await;
    assert!(matches!(username, Err(AgentError::FieldNotSet)));

    // A pending request does not turn a revoked creator into `pending`.
    let admin = Actor {
        user_id: user(ADMIN),
    };
    vault
        .service
        .revoke(
            &admin,
            TEAM,
            item,
            Ok(user(AGENT)),
            Ok(RevokeBody {
                expected_permission_revision: 0,
                scope: RevokeScope::GrantAndApproval,
            }),
        )
        .await
        .unwrap();
    let requested = vault
        .service
        .request_access(
            call(),
            item,
            Ok(AccessRequestBody {
                permission: Permission::View,
            }),
        )
        .await
        .unwrap();
    assert!(matches!(requested, Requested::Pending(_)));
    let result = vault
        .service
        .disclose(call(), item, disclose_password())
        .await;
    assert!(matches!(result, Err(AgentError::NotGranted)));
}

#[tokio::test]
async fn human_and_team_grants_never_confer_agent_use() {
    let vault = vault();
    let item = insert(
        &vault,
        1,
        HUMAN,
        ItemKind::Login,
        vec![
            team_edit(),
            Grant {
                kind: GranteeKind::User,
                id: AGENT.into(),
                permission: Permission::Edit,
            },
        ],
        values("user", "secret"),
    );
    let result = vault
        .service
        .disclose(call(), item, disclose_password())
        .await;
    assert!(matches!(result, Err(AgentError::NotGranted)));
    assert_eq!(vault.provider.reads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn private_human_items_are_outside_the_agent_catalog() {
    let vault = vault();
    let private = insert(&vault, 1, HUMAN, ItemKind::Login, vec![], values("u", "p"));
    insert(
        &vault,
        2,
        HUMAN,
        ItemKind::Card,
        vec![team_edit()],
        values("u", "p"),
    );
    let page = vault
        .service
        .search(call(), SearchQuery::parse(None, None, None))
        .await
        .unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(page.items[0].id, ItemId(Uuid::from_u128(2)));
    assert_eq!(page.items[0].access.status, AccessStatus::RequestAccess);
    assert_eq!(vault.agents.audits.lock().unwrap().len(), 1);
    let result = vault.service.my_request(call(), private).await;
    assert!(matches!(result, Err(AgentError::NotFound)));
}

#[tokio::test]
async fn shared_grant_needs_standing_approval_and_approval_grants_it() {
    let vault = vault();
    let item = insert(
        &vault,
        1,
        HUMAN,
        ItemKind::Api,
        vec![team_edit(), agent_grant(Permission::View)],
        values("key-1", "secret-1"),
    );
    // A grant without approval and no request is not granted, not pending.
    let result = vault
        .service
        .disclose(call(), item, disclose_password())
        .await;
    assert!(matches!(result, Err(AgentError::NotGranted)));

    let Requested::Pending(state) = vault
        .service
        .request_access(
            call(),
            item,
            Ok(AccessRequestBody {
                permission: Permission::View,
            }),
        )
        .await
        .unwrap()
    else {
        panic!("expected a pending request");
    };
    let reviewers = vault.agents.events.lock().unwrap()[0].reviewers.clone();
    assert!(reviewers.iter().any(|reviewer| reviewer.as_ref() == HUMAN));
    assert!(reviewers.iter().any(|reviewer| reviewer.as_ref() == ADMIN));
    assert!(!reviewers.iter().any(|reviewer| reviewer.as_ref() == AGENT));

    let human = Actor {
        user_id: user(HUMAN),
    };
    let resolved = vault
        .service
        .resolve(
            &human,
            TEAM,
            item,
            state.request_id.unwrap(),
            Ok(ResolveRequest::Approve {
                revision: state.revision,
                permission: Permission::Edit,
            }),
        )
        .await
        .unwrap();
    assert_eq!(resolved.status, RequestStatus::Approved);
    assert_eq!(resolved.access.use_basis, Some(UseBasis::ApprovedGrant));
    assert!(resolved.access.can_update);
    assert!(!resolved.access.can_set_totp);

    // The selector must match the stored kind; the API secret is the password slot.
    let login = vault
        .service
        .disclose(call(), item, disclose_password())
        .await;
    assert!(matches!(login, Err(AgentError::Invalid)));
    let secret = vault
        .service
        .disclose(
            call(),
            item,
            serde_json::from_value(serde_json::json!({
                "selector": {"kind": "api", "field": "secret"},
                "purpose": "copy",
            }))
            .map_err(|_| AgentError::Invalid),
        )
        .await
        .unwrap();
    assert_eq!(secret.value.0, "secret-1");
    let key = vault
        .service
        .disclose(
            call(),
            item,
            serde_json::from_value(serde_json::json!({
                "selector": {"kind": "api", "field": "key"},
                "purpose": "copy",
            }))
            .map_err(|_| AgentError::Invalid),
        )
        .await
        .unwrap();
    assert_eq!(key.value.0, "key-1");

    // Delivery sends the reviewer notification and the agent's resolution hint.
    assert_eq!(vault.service.deliver_access_events().await.unwrap(), 2);
    let delivered = vault.sink.delivered.lock().unwrap();
    assert_eq!(delivered[1].status, StoredRequestStatus::Approved);
    assert_eq!(delivered[1].agent.as_ref(), AGENT);
}

#[tokio::test]
async fn unsupported_kinds_are_requestable_but_never_disclosed_or_updated() {
    let vault = vault();
    let item = insert(
        &vault,
        1,
        HUMAN,
        ItemKind::Card,
        vec![team_edit(), agent_grant(Permission::Edit)],
        values("4111", "123"),
    );
    // Policy errors precede kind errors; nothing awaits review, so not granted.
    let unapproved = vault
        .service
        .disclose(call(), item, disclose_password())
        .await;
    assert!(matches!(unapproved, Err(AgentError::NotGranted)));
    vault.agents.rows.lock().unwrap().insert(
        (item.0, AGENT.into()),
        AgentAccessRow {
            approved: true,
            permission_revision: 1,
            request: None,
        },
    );
    let disclosed = vault
        .service
        .disclose(call(), item, disclose_password())
        .await;
    assert!(matches!(disclosed, Err(AgentError::UnsupportedKind)));
    let updated = vault
        .service
        .update(
            call(),
            item,
            serde_json::from_value(serde_json::json!({
                "operationId": Uuid::now_v7(),
                "expectedVersion": 1,
                "metadataPatch": {"name": "Renamed"},
            }))
            .map_err(|_| AgentError::Invalid),
        )
        .await;
    assert!(matches!(updated, Err(AgentError::UnsupportedKind)));
    assert_eq!(vault.provider.reads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn update_replaces_one_slot_and_preserves_everything_else() {
    let vault = vault();
    let item = insert(
        &vault,
        1,
        AGENT,
        ItemKind::Login,
        vec![team_edit(), agent_grant(Permission::Edit)],
        values("ünïcode user", "old"),
    );
    let operation = Uuid::now_v7();
    let patch = || {
        serde_json::from_value::<AgentPatchItem>(serde_json::json!({
            "operationId": operation,
            "expectedVersion": 1,
            "secretPatch": {"kind": "login", "password": "new"},
        }))
        .map_err(|_| AgentError::Invalid)
    };
    let updated = vault.service.update(call(), item, patch()).await.unwrap();
    assert_eq!(updated.version, 2);
    {
        let stored = vault.provider.stored.lock().unwrap();
        let (version, _, values) = stored.get(&item.0).unwrap();
        assert_eq!(*version, 2);
        assert_eq!(values.username.0, "ünïcode user");
        assert_eq!(values.password.0, "new");
        assert_eq!(values.notes.0, "notes ✓");
        let fields: Vec<_> = values
            .fields
            .iter()
            .map(|field| (field.label.as_str(), field.value.0.as_str()))
            .collect();
        assert_eq!(fields, [("PIN", "1"), ("PIN", "2")]);
    }

    // The same operation replays its result instead of writing again.
    let replayed = vault.service.update(call(), item, patch()).await.unwrap();
    assert_eq!(replayed.version, 2);
    assert_eq!(
        vault
            .provider
            .stored
            .lock()
            .unwrap()
            .get(&item.0)
            .unwrap()
            .0,
        2
    );

    // A different operation at a stale version writes nothing.
    let stale = vault
        .service
        .update(
            call(),
            item,
            serde_json::from_value(serde_json::json!({
                "operationId": Uuid::now_v7(),
                "expectedVersion": 1,
                "metadataPatch": {"url": null},
            }))
            .map_err(|_| AgentError::Invalid),
        )
        .await;
    assert!(matches!(stale, Err(AgentError::Conflict)));
    assert_eq!(
        vault
            .provider
            .stored
            .lock()
            .unwrap()
            .get(&item.0)
            .unwrap()
            .0,
        2
    );
}

#[test]
fn a_disclosure_for_a_request_header_is_accepted_beside_copy() {
    for purpose in ["copy", "request_header"] {
        let request = serde_json::from_value::<DiscloseRequest>(serde_json::json!({
            "selector": {"kind": "api", "field": "secret"},
            "purpose": purpose,
        }));
        assert!(request.is_ok(), "{purpose}");
    }
}

#[tokio::test]
async fn closed_wire_shapes_reject_unknown_fields_and_type_purpose() {
    for body in [
        serde_json::json!({"selector": {"kind": "login", "field": "notes"}, "purpose": "copy"}),
        serde_json::json!({"selector": {"kind": "login", "field": "password"}, "purpose": "type"}),
        serde_json::json!({"selector": {"kind": "card", "field": "number"}, "purpose": "copy"}),
        serde_json::json!({"selector": {"kind": "login", "field": "password", "label": "PIN"}, "purpose": "copy"}),
    ] {
        assert!(serde_json::from_value::<DiscloseRequest>(body).is_err());
    }
    for body in [
        serde_json::json!({"operationId": Uuid::now_v7(), "name": "x", "kind": "login", "secret": {"kind": "login", "password": "p"}}),
        serde_json::json!({"operationId": Uuid::now_v7(), "name": "x", "folderId": null, "secret": {"kind": "login", "password": "p"}}),
        serde_json::json!({"operationId": Uuid::now_v7(), "name": "x", "secret": {"kind": "note", "password": "p"}}),
    ] {
        assert!(serde_json::from_value::<AgentCreateItem>(body).is_err());
    }
}

#[tokio::test]
async fn human_sharing_keeps_agent_grants_and_never_shows_them() {
    let vault = vault();
    let item = insert(
        &vault,
        1,
        HUMAN,
        ItemKind::Login,
        vec![team_edit(), agent_grant(Permission::View)],
        values("u", "p"),
    );
    let human = Actor {
        user_id: user(HUMAN),
    };
    let grants = vault
        .service
        .vault
        .grants(&human, TEAM, item)
        .await
        .unwrap();
    assert!(
        grants
            .iter()
            .all(|grant| !matches!(grant.kind, GranteeKind::Agent))
    );
    let shared = vault
        .service
        .vault
        .share(&human, TEAM, item, vec![agent_grant(Permission::Edit)])
        .await;
    assert!(matches!(shared, Err(Error::Invalid)));
    vault
        .service
        .vault
        .share(&human, TEAM, item, vec![])
        .await
        .unwrap();
    let record = vault
        .items
        .records
        .lock()
        .unwrap()
        .get(&item.0)
        .unwrap()
        .clone();
    assert_eq!(record.grants.len(), 1);
    assert!(matches!(record.grants[0].kind, GranteeKind::Agent));
    let view = vault.service.vault.get(&human, TEAM, item).await.unwrap();
    assert_eq!(view.share_count, 0);
    assert!(!view.shared);
}

#[tokio::test]
async fn request_bounds_dedupe_and_deny_cooldown() {
    let vault = vault();
    let item = insert(
        &vault,
        1,
        HUMAN,
        ItemKind::Login,
        vec![team_edit()],
        values("u", "p"),
    );
    let body = || {
        Ok(AccessRequestBody {
            permission: Permission::View,
        })
    };
    let Requested::Pending(first) = vault
        .service
        .request_access(call(), item, body())
        .await
        .unwrap()
    else {
        panic!("expected pending");
    };
    let Requested::Pending(again) = vault
        .service
        .request_access(call(), item, body())
        .await
        .unwrap()
    else {
        panic!("expected pending");
    };
    assert_eq!(first.request_id, again.request_id);
    assert_eq!(vault.agents.events.lock().unwrap().len(), 1);

    let admin = Actor {
        user_id: user(ADMIN),
    };
    vault
        .service
        .resolve(
            &admin,
            TEAM,
            item,
            first.request_id.unwrap(),
            Ok(ResolveRequest::Deny {
                revision: first.revision,
            }),
        )
        .await
        .unwrap();
    let cooling = vault.service.request_access(call(), item, body()).await;
    let Err(AgentError::RateLimited { retry_after_ms }) = cooling else {
        panic!("expected a cooldown");
    };
    assert!(retry_after_ms > 3_500_000 && retry_after_ms <= 3_600_001);
}

#[tokio::test]
async fn non_managers_cannot_review_and_see_no_requests() {
    let vault = vault();
    let item = insert(
        &vault,
        1,
        ADMIN,
        ItemKind::Login,
        vec![team_edit()],
        values("u", "p"),
    );
    let Requested::Pending(state) = vault
        .service
        .request_access(
            call(),
            item,
            Ok(AccessRequestBody {
                permission: Permission::View,
            }),
        )
        .await
        .unwrap()
    else {
        panic!("expected pending");
    };
    let teammate = Actor {
        user_id: user(HUMAN),
    };
    let page = vault
        .service
        .pending_requests(
            &teammate,
            TEAM,
            service::review::ReviewQuery::parse(None, None, None, None),
        )
        .await
        .unwrap();
    assert!(page.requests.is_empty());
    let resolved = vault
        .service
        .resolve(
            &teammate,
            TEAM,
            item,
            state.request_id.unwrap(),
            Ok(ResolveRequest::Approve {
                revision: state.revision,
                permission: Permission::View,
            }),
        )
        .await;
    assert!(matches!(resolved, Err(AgentError::Forbidden)));
    let reviewers = vault.agents.events.lock().unwrap()[0].reviewers.clone();
    assert!(!reviewers.iter().any(|reviewer| reviewer.as_ref() == HUMAN));
}

#[tokio::test]
async fn totp_code_refreshes_once_for_an_ambiguous_window() {
    let vault = vault();
    let item = insert(
        &vault,
        1,
        AGENT,
        ItemKind::Login,
        vec![team_edit(), agent_grant(Permission::Edit)],
        values("u", "p"),
    );
    let key = TotpKeyId(Uuid::now_v7());
    vault
        .items
        .records
        .lock()
        .unwrap()
        .get_mut(&item.0)
        .unwrap()
        .totp_key_id = Some(key);
    vault
        .provider
        .totp_seeds
        .lock()
        .unwrap()
        .insert(key.0, SecretString("JBSWY3DP".into()));
    // Wake validation reads the clock first; then attempt one brackets 88.5..88.6
    // (ambiguous), attempt two brackets 100..100.2 and finishes at 101.25.
    let wake_check = Utc::now();
    let at = |milliseconds: i64| DateTime::from_timestamp_millis(milliseconds).unwrap();
    let samples = Arc::new(Mutex::new(vec![
        wake_check,
        at(88_500),
        at(88_600),
        at(100_000),
        at(100_200),
        at(101_250),
    ]));
    let clock_samples = samples.clone();
    let mut service = vault.service;
    service.clock = Arc::new(move || clock_samples.lock().unwrap().remove(0));
    let code = service
        .totp_code(
            AgentCall {
                wake: Some(Uuid::now_v7().to_string()),
                ..call()
            },
            item,
            Ok(TotpCodeRequest {
                purpose: AgentPurpose::Copy,
            }),
        )
        .await
        .unwrap();
    assert_eq!(code.expires_at, at(118_000));
    assert_eq!(code.valid_for_ms, 16_750);
    assert_eq!(code.period_seconds, 30);
    assert!(samples.lock().unwrap().is_empty());
}

fn set_totp_body(operation: Uuid) -> Result<AgentSetTotp, AgentError> {
    Ok(AgentSetTotp {
        operation_id: operation,
        expected_version: 1,
        seed: SecretString("JBSWY3DPEHPK3PXP".into()),
    })
}

fn creator_login(vault: &Vault, id: u128) -> ItemId {
    insert(
        vault,
        id,
        AGENT,
        ItemKind::Login,
        vec![team_edit(), agent_grant(Permission::Edit)],
        values("u", "p"),
    )
}

#[tokio::test]
async fn totp_operation_cannot_alias_another_items_or_a_retired_enrollment() {
    let vault = vault();
    let other = creator_login(&vault, 1);
    let mine = creator_login(&vault, 2);
    let key = Uuid::now_v7();
    vault
        .service
        .set_totp(call(), other, set_totp_body(key))
        .await
        .unwrap();
    let seeded = vault.provider.calls.load(Ordering::SeqCst);

    // The same operation on another item would overwrite the first item's seed.
    let aliased = vault
        .service
        .set_totp(call(), mine, set_totp_body(key))
        .await;
    assert!(matches!(aliased, Err(AgentError::Conflict)));
    assert_eq!(vault.provider.calls.load(Ordering::SeqCst), seeded);

    let retired = Uuid::now_v7();
    vault
        .agents
        .stage_totp(
            TEAM,
            mine,
            TotpKeyId(retired),
            &ports::IntentAgent {
                agent: user(AGENT),
                wake: WakeId(Uuid::now_v7()),
                action: AgentAction::AgentTotpSetup,
            },
        )
        .await
        .unwrap();
    vault.agents.retired.lock().unwrap().push(retired);
    let reused = vault
        .service
        .set_totp(call(), mine, set_totp_body(retired))
        .await;
    assert!(matches!(reused, Err(AgentError::Conflict)));
    assert_eq!(vault.provider.calls.load(Ordering::SeqCst), seeded);
}

#[tokio::test]
async fn totp_replay_of_the_active_generation_audits_without_reseeding() {
    let vault = vault();
    let item = creator_login(&vault, 1);
    let key = Uuid::now_v7();
    vault
        .service
        .set_totp(call(), item, set_totp_body(key))
        .await
        .unwrap();
    vault.agents.audits.lock().unwrap().clear();
    let seeded = vault.provider.calls.load(Ordering::SeqCst);
    vault
        .service
        .set_totp(call(), item, set_totp_body(key))
        .await
        .unwrap();
    assert_eq!(vault.provider.calls.load(Ordering::SeqCst), seeded);
    let audits = vault.agents.audits.lock().unwrap();
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0].action, AgentAction::AgentTotpSetup);
    assert_eq!(audits[0].event_id, key);
}

#[tokio::test]
async fn a_create_operation_id_is_not_reusable_for_totp_setup() {
    let vault = vault();
    let operation = Uuid::now_v7();
    let Written::Created(created) = vault
        .service
        .create(
            call(),
            serde_json::from_value(serde_json::json!({
                "operationId": operation,
                "name": "Example",
                "secret": {"kind": "login", "password": "hunter2"},
            }))
            .map_err(|_| AgentError::Invalid),
        )
        .await
        .unwrap()
    else {
        panic!("expected a new item");
    };
    let before = vault.provider.calls.load(Ordering::SeqCst);
    let enrollments = vault.items.enrollments.lock().unwrap().len();
    let reused = vault
        .service
        .set_totp(call(), created.item.id, set_totp_body(operation))
        .await;
    assert!(matches!(reused, Err(AgentError::Conflict)));
    assert_eq!(vault.provider.calls.load(Ordering::SeqCst), before);
    assert_eq!(vault.items.enrollments.lock().unwrap().len(), enrollments);
}

#[tokio::test]
async fn an_interrupted_agent_write_completes_with_its_intent_under_a_human_reconcile() {
    let vault = vault();
    let item = creator_login(&vault, 1);
    let operation = Uuid::now_v7();
    // The agent's attempt stopped after the provider accepted its write.
    let mut record = vault
        .items
        .records
        .lock()
        .unwrap()
        .get(&item.0)
        .unwrap()
        .clone();
    record.metadata.version = 2;
    vault
        .agents
        .stage(
            operation,
            &record,
            &ports::IntentAgent {
                agent: user(AGENT),
                wake: WakeId(Uuid::now_v7()),
                action: AgentAction::AgentUpdate,
            },
        )
        .await
        .unwrap();
    vault
        .provider
        .write(TEAM, item, 1, operation, &values("u", "new"))
        .await
        .unwrap();
    // A human disclosure reconciles it; the intent's audit completes with it.
    let human = Actor {
        user_id: user(HUMAN),
    };
    vault
        .service
        .vault
        .reveal(&human, TEAM, item, None, false)
        .await
        .unwrap();
    assert_eq!(*vault.items.reconciled.lock().unwrap(), vec![operation]);
    assert_eq!(
        vault
            .items
            .records
            .lock()
            .unwrap()
            .get(&item.0)
            .unwrap()
            .metadata
            .version,
        2
    );
}

#[tokio::test]
async fn an_update_whose_authority_ends_during_the_read_writes_nothing() {
    let vault = vault();
    let item = creator_login(&vault, 1);
    // Admission is the first directory lookup; the post-read recheck the next.
    *vault.directory.revoke_after.lock().unwrap() = Some(1);
    let result = vault
        .service
        .update(
            call(),
            item,
            serde_json::from_value(serde_json::json!({
                "operationId": Uuid::now_v7(),
                "expectedVersion": 1,
                "secretPatch": {"kind": "login", "password": "new"},
            }))
            .map_err(|_| AgentError::Invalid),
        )
        .await;
    assert!(matches!(result, Err(AgentError::InvalidAgent)));
    assert_eq!(
        vault
            .provider
            .stored
            .lock()
            .unwrap()
            .get(&item.0)
            .unwrap()
            .0,
        1
    );
    assert!(vault.items.staged.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_failing_event_is_deferred_and_does_not_block_later_events() {
    let vault = vault();
    let first = insert(
        &vault,
        1,
        HUMAN,
        ItemKind::Login,
        vec![team_edit()],
        values("u", "p"),
    );
    let second = insert(
        &vault,
        2,
        HUMAN,
        ItemKind::Login,
        vec![team_edit()],
        values("u", "p"),
    );
    for item in [first, second] {
        vault
            .service
            .request_access(
                call(),
                item,
                Ok(AccessRequestBody {
                    permission: Permission::View,
                }),
            )
            .await
            .unwrap();
    }
    let failing = vault.agents.events.lock().unwrap()[0].id;
    vault.sink.failing.lock().unwrap().push(failing);
    assert_eq!(vault.service.deliver_access_events().await.unwrap(), 1);
    assert_eq!(*vault.agents.deferred.lock().unwrap(), vec![failing]);
    assert_eq!(vault.sink.delivered.lock().unwrap()[0].item, second);
}

#[tokio::test]
async fn reviewer_notifications_keep_the_name_from_request_time() {
    let vault = vault();
    let item = insert(
        &vault,
        1,
        HUMAN,
        ItemKind::Login,
        vec![team_edit()],
        values("u", "p"),
    );
    vault
        .service
        .request_access(
            call(),
            item,
            Ok(AccessRequestBody {
                permission: Permission::View,
            }),
        )
        .await
        .unwrap();
    vault
        .items
        .records
        .lock()
        .unwrap()
        .get_mut(&item.0)
        .unwrap()
        .metadata
        .name = "Renamed privately".into();
    vault.service.deliver_access_events().await.unwrap();
    assert_eq!(vault.sink.delivered.lock().unwrap()[0].item_name, "Item");
}

#[tokio::test]
async fn item_review_lists_a_creator_grant_without_a_request() {
    let vault = vault();
    let item = creator_login(&vault, 1);
    let admin = Actor {
        user_id: user(ADMIN),
    };
    let page = vault
        .service
        .pending_requests(
            &admin,
            TEAM,
            service::review::ReviewQuery::parse(Some(item.0.to_string()), None, None, None),
        )
        .await
        .unwrap();
    assert_eq!(page.requests.len(), 1);
    let state = &page.requests[0];
    assert_eq!(state.agent_account_id.as_ref(), AGENT);
    assert_eq!(state.status, RequestStatus::None);
    assert_eq!(state.revision, 0);
    assert_eq!(state.access.use_basis, Some(UseBasis::CreatorGrant));
    assert_eq!(state.access.permission_revision, 0);
    // The agent's owner also manages items their agent created.
    let owner = Actor {
        user_id: user(HUMAN),
    };
    let owner_page = vault
        .service
        .pending_requests(
            &owner,
            TEAM,
            service::review::ReviewQuery::parse(Some(item.0.to_string()), None, None, None),
        )
        .await
        .unwrap();
    assert_eq!(owner_page.requests.len(), 1);
    assert_eq!(owner_page.requests[0].agent_account_id.as_ref(), AGENT);

    // Another non-admin teammate who does not own the agent cannot review it.
    let teammate_id = "macro|teammate@example.test";
    vault
        .items
        .memberships
        .lock()
        .unwrap()
        .insert(teammate_id.into(), vec![TEAM]);
    let teammate = Actor {
        user_id: user(teammate_id),
    };
    let denied = vault
        .service
        .pending_requests(
            &teammate,
            TEAM,
            service::review::ReviewQuery::parse(Some(item.0.to_string()), None, None, None),
        )
        .await;
    assert!(matches!(denied, Err(AgentError::Forbidden)));
}

#[tokio::test]
async fn agent_review_lists_one_agents_requests_and_access_on_managed_items() {
    let vault = vault();
    let granted = creator_login(&vault, 1);
    let requested = insert(
        &vault,
        2,
        HUMAN,
        ItemKind::Login,
        vec![team_edit()],
        values("u", "p"),
    );
    insert(
        &vault,
        3,
        HUMAN,
        ItemKind::Login,
        vec![team_edit()],
        values("u", "p"),
    );
    vault
        .service
        .request_access(
            call(),
            requested,
            Ok(AccessRequestBody {
                permission: Permission::View,
            }),
        )
        .await
        .unwrap();
    let admin = Actor {
        user_id: user(ADMIN),
    };

    let first = vault
        .service
        .pending_requests(
            &admin,
            TEAM,
            service::review::ReviewQuery::parse(None, Some(AGENT.into()), Some("1".into()), None),
        )
        .await
        .unwrap();
    let second = vault
        .service
        .pending_requests(
            &admin,
            TEAM,
            service::review::ReviewQuery::parse(
                None,
                Some(AGENT.into()),
                Some("1".into()),
                first.next_cursor.clone(),
            ),
        )
        .await
        .unwrap();

    assert_eq!(first.requests.len(), 1);
    assert_eq!(first.requests[0].item_id, granted);
    assert_eq!(first.requests[0].status, RequestStatus::None);
    assert_eq!(
        first.requests[0].access.use_basis,
        Some(UseBasis::CreatorGrant)
    );
    assert_eq!(
        first.requests[0].access.grant_permission,
        Some(Permission::Edit)
    );
    assert_eq!(first.next_cursor, Some(granted.0.to_string()));
    assert_eq!(second.requests.len(), 1);
    assert_eq!(second.requests[0].item_id, requested);
    assert_eq!(second.requests[0].status, RequestStatus::Pending);
    assert_eq!(second.next_cursor, None);

    // The agent's owner manages items they created and items their agent created.
    let owner = Actor {
        user_id: user(HUMAN),
    };
    let own = vault
        .service
        .pending_requests(
            &owner,
            TEAM,
            service::review::ReviewQuery::parse(None, Some(AGENT.into()), None, None),
        )
        .await
        .unwrap();
    let own_ids: Vec<_> = own.requests.iter().map(|state| state.item_id).collect();
    assert_eq!(own_ids, vec![granted, requested]);

    // Another non-admin member manages neither the owner's nor the agent's items.
    let teammate_id = "macro|teammate@example.test";
    vault
        .items
        .memberships
        .lock()
        .unwrap()
        .insert(teammate_id.into(), vec![TEAM]);
    let teammate = Actor {
        user_id: user(teammate_id),
    };
    let none = vault
        .service
        .pending_requests(
            &teammate,
            TEAM,
            service::review::ReviewQuery::parse(None, Some(AGENT.into()), None, None),
        )
        .await
        .unwrap();
    assert!(none.requests.is_empty());

    let both = vault
        .service
        .pending_requests(
            &admin,
            TEAM,
            service::review::ReviewQuery::parse(
                Some(granted.0.to_string()),
                Some(AGENT.into()),
                None,
                None,
            ),
        )
        .await;
    assert!(matches!(both, Err(AgentError::Invalid)));
}

#[tokio::test]
async fn a_totp_operation_id_is_not_reusable_for_an_update() {
    let vault = vault();
    let item = creator_login(&vault, 1);
    let operation = Uuid::now_v7();
    vault
        .service
        .set_totp(call(), item, set_totp_body(operation))
        .await
        .unwrap();
    let reused = vault
        .service
        .update(
            call(),
            item,
            serde_json::from_value(serde_json::json!({
                "operationId": operation,
                "expectedVersion": 1,
                "secretPatch": {"kind": "login", "password": "new"},
            }))
            .map_err(|_| AgentError::Invalid),
        )
        .await;
    assert!(matches!(reused, Err(AgentError::Conflict)));
    assert_eq!(
        vault
            .provider
            .stored
            .lock()
            .unwrap()
            .get(&item.0)
            .unwrap()
            .0,
        1
    );
    assert!(vault.items.staged.lock().unwrap().is_empty());
}

#[tokio::test]
async fn staging_rejects_a_key_owned_by_another_item_even_without_the_precheck() {
    let vault = vault();
    let other = creator_login(&vault, 1);
    let mine = creator_login(&vault, 2);
    let key = TotpKeyId(Uuid::now_v7());
    let publisher = ports::IntentAgent {
        agent: user(AGENT),
        wake: WakeId(Uuid::now_v7()),
        action: AgentAction::AgentTotpSetup,
    };
    vault
        .agents
        .stage_totp(TEAM, other, key, &publisher)
        .await
        .unwrap();
    // A stale caller whose precheck saw the key unused must not proceed.
    let stale = vault.agents.stage_totp(TEAM, mine, key, &publisher).await;
    assert!(matches!(stale, Err(Error::Conflict)));
    // The same agent resuming its own pending setup with a new wake proceeds.
    let resumed = ports::IntentAgent {
        wake: WakeId(Uuid::now_v7()),
        ..publisher
    };
    vault
        .agents
        .stage_totp(TEAM, other, key, &resumed)
        .await
        .unwrap();
}

/// Approve the agent's pending request with Edit and return its request id.
async fn approved_request(vault: &Vault, item: ItemId) -> Uuid {
    let Requested::Pending(state) = vault
        .service
        .request_access(
            call(),
            item,
            Ok(AccessRequestBody {
                permission: Permission::Edit,
            }),
        )
        .await
        .unwrap()
    else {
        panic!("expected a pending request");
    };
    let admin = Actor {
        user_id: user(ADMIN),
    };
    let request = state.request_id.unwrap();
    vault
        .service
        .resolve(
            &admin,
            TEAM,
            item,
            request,
            Ok(ResolveRequest::Approve {
                revision: state.revision,
                permission: Permission::Edit,
            }),
        )
        .await
        .unwrap();
    request
}

#[tokio::test]
async fn an_update_cannot_reuse_a_request_id_as_its_operation() {
    let vault = vault();
    let item = insert(
        &vault,
        1,
        HUMAN,
        ItemKind::Login,
        vec![team_edit()],
        values("u", "p"),
    );
    let request = approved_request(&vault, item).await;
    let reused = vault
        .service
        .update(
            call(),
            item,
            serde_json::from_value(serde_json::json!({
                "operationId": request,
                "expectedVersion": 1,
                "secretPatch": {"kind": "login", "password": "new"},
            }))
            .map_err(|_| AgentError::Invalid),
        )
        .await;
    assert!(matches!(reused, Err(AgentError::Conflict)));
    assert_eq!(
        vault
            .provider
            .stored
            .lock()
            .unwrap()
            .get(&item.0)
            .unwrap()
            .0,
        1
    );
    assert!(vault.items.staged.lock().unwrap().is_empty());

    // An ordinary update of the same item still succeeds and retries cleanly.
    let operation = Uuid::now_v7();
    let patch = || {
        serde_json::from_value::<AgentPatchItem>(serde_json::json!({
            "operationId": operation,
            "expectedVersion": 1,
            "secretPatch": {"kind": "login", "password": "new"},
        }))
        .map_err(|_| AgentError::Invalid)
    };
    assert_eq!(
        vault
            .service
            .update(call(), item, patch())
            .await
            .unwrap()
            .version,
        2
    );
    assert_eq!(
        vault
            .service
            .update(call(), item, patch())
            .await
            .unwrap()
            .version,
        2
    );
}

#[tokio::test]
async fn a_verification_seed_cannot_reuse_a_request_id_as_its_operation() {
    let vault = vault();
    let item = creator_login(&vault, 1);
    // Revoke the creator grant so the agent must request, then approve Edit.
    let admin = Actor {
        user_id: user(ADMIN),
    };
    vault
        .service
        .revoke(
            &admin,
            TEAM,
            item,
            Ok(user(AGENT)),
            Ok(RevokeBody {
                expected_permission_revision: 0,
                scope: RevokeScope::GrantAndApproval,
            }),
        )
        .await
        .unwrap();
    let request = approved_request(&vault, item).await;
    let before = vault.provider.calls.load(Ordering::SeqCst);
    let enrollments = vault.items.enrollments.lock().unwrap().len();
    let reused = vault
        .service
        .set_totp(call(), item, set_totp_body(request))
        .await;
    assert!(matches!(reused, Err(AgentError::Conflict)));
    assert_eq!(vault.provider.calls.load(Ordering::SeqCst), before);
    assert_eq!(vault.items.enrollments.lock().unwrap().len(), enrollments);

    // A fresh operation still enrolls, and its retry is an idempotent replay.
    let operation = Uuid::now_v7();
    vault
        .service
        .set_totp(call(), item, set_totp_body(operation))
        .await
        .unwrap();
    let seeded = vault.provider.calls.load(Ordering::SeqCst);
    vault
        .service
        .set_totp(call(), item, set_totp_body(operation))
        .await
        .unwrap();
    assert_eq!(vault.provider.calls.load(Ordering::SeqCst), seeded);
}

#[test]
fn a_patch_clears_the_optional_identifier_but_never_the_secret() {
    let patch =
        |json: serde_json::Value| -> AgentSecretPatch { serde_json::from_value(json).unwrap() };
    let mut stored = values("account", "secret");
    patch(serde_json::json!({"kind": "login", "username": ""}))
        .apply(&mut stored)
        .unwrap();
    assert_eq!(stored.username.0, "");
    assert_eq!(stored.password.0, "secret");

    let mut stored = values("key", "secret");
    patch(serde_json::json!({"kind": "api", "key": ""}))
        .apply(&mut stored)
        .unwrap();
    assert_eq!(stored.username.0, "");

    for empty_secret in [
        serde_json::json!({"kind": "login", "password": ""}),
        serde_json::json!({"kind": "api", "secret": ""}),
    ] {
        let mut stored = values("account", "secret");
        assert!(matches!(
            patch(empty_secret).apply(&mut stored),
            Err(AgentError::Invalid)
        ));
        assert_eq!(stored.password.0, "secret");
    }
}

fn human_write(operation: Uuid, expected_version: i32) -> WriteItem {
    WriteItem {
        operation_id: operation,
        name: "Item".into(),
        kind: ItemKind::Login,
        url: None,
        folder_id: None,
        favorite: false,
        private: false,
        expected_version: Some(expected_version),
        values: values("u", "human"),
    }
}

fn agent_patch(operation: Uuid, expected_version: i32) -> Result<AgentPatchItem, AgentError> {
    serde_json::from_value(serde_json::json!({
        "operationId": operation,
        "expectedVersion": expected_version,
        "secretPatch": {"kind": "login", "password": "agent"},
    }))
    .map_err(|_| AgentError::Invalid)
}

#[tokio::test]
async fn an_agent_update_never_replays_a_human_write() {
    let vault = vault();
    let item = creator_login(&vault, 1);
    let human = Actor {
        user_id: user(HUMAN),
    };
    let operation = Uuid::now_v7();
    vault
        .service
        .vault
        .update(&human, TEAM, item, human_write(operation, 1))
        .await
        .unwrap();
    let replayed = vault
        .service
        .update(call(), item, agent_patch(operation, 1))
        .await;
    assert!(matches!(replayed, Err(AgentError::Conflict)));
}

#[tokio::test]
async fn a_human_update_never_replays_an_agent_write() {
    let vault = vault();
    let item = creator_login(&vault, 1);
    let operation = Uuid::now_v7();
    vault
        .service
        .update(call(), item, agent_patch(operation, 1))
        .await
        .unwrap();
    let human = Actor {
        user_id: user(HUMAN),
    };
    let replayed = vault
        .service
        .vault
        .update(&human, TEAM, item, human_write(operation, 1))
        .await;
    assert!(matches!(replayed, Err(Error::Conflict)));
}

#[tokio::test]
async fn an_agent_update_never_replays_its_own_create() {
    let vault = vault();
    let operation = Uuid::now_v7();
    let Written::Created(created) = vault
        .service
        .create(
            call(),
            serde_json::from_value(serde_json::json!({
                "operationId": operation,
                "name": "Example",
                "secret": {"kind": "login", "password": "hunter2"},
            }))
            .map_err(|_| AgentError::Invalid),
        )
        .await
        .unwrap()
    else {
        panic!("expected a new item");
    };
    let replayed = vault
        .service
        .update(call(), created.item.id, agent_patch(operation, 0))
        .await;
    assert!(matches!(replayed, Err(AgentError::Conflict)));
}

#[tokio::test]
async fn a_grant_whose_approval_was_revoked_reports_and_fails_as_not_granted() {
    let vault = vault();
    let item = insert(
        &vault,
        1,
        HUMAN,
        ItemKind::Login,
        vec![team_edit()],
        values("u", "p"),
    );
    approved_request(&vault, item).await;
    let revision = vault
        .agents
        .rows
        .lock()
        .unwrap()
        .values()
        .next()
        .unwrap()
        .permission_revision;
    let admin = Actor {
        user_id: user(ADMIN),
    };
    vault
        .service
        .revoke(
            &admin,
            TEAM,
            item,
            Ok(user(AGENT)),
            Ok(RevokeBody {
                expected_permission_revision: revision,
                scope: RevokeScope::Approval,
            }),
        )
        .await
        .unwrap();
    let hit = vault
        .service
        .search(call(), SearchQuery::parse(None, None, None))
        .await
        .unwrap()
        .items
        .into_iter()
        .find(|hit| hit.id == item)
        .unwrap();
    assert_eq!(hit.access.status, AccessStatus::RequestAccess);
    let result = vault
        .service
        .disclose(call(), item, disclose_password())
        .await;
    assert!(matches!(result, Err(AgentError::NotGranted)));
}

#[tokio::test]
async fn revoking_an_agent_with_no_access_row_or_grant_is_not_found() {
    let vault = vault();
    let item = insert(
        &vault,
        1,
        HUMAN,
        ItemKind::Login,
        vec![team_edit()],
        values("u", "p"),
    );
    let admin = Actor {
        user_id: user(ADMIN),
    };
    let revoked = vault
        .service
        .revoke(
            &admin,
            TEAM,
            item,
            Ok(user("macro|stranger@example.test")),
            Ok(RevokeBody {
                expected_permission_revision: 0,
                scope: RevokeScope::GrantAndApproval,
            }),
        )
        .await;
    assert!(matches!(revoked, Err(AgentError::NotFound)));
    assert!(vault.agents.rows.lock().unwrap().is_empty());
    assert!(vault.agents.audits.lock().unwrap().is_empty());
}

/// The `access` JSON a reviewer reads for the agent on `item`.
async fn reviewed_access(vault: &Vault, item: ItemId) -> serde_json::Value {
    let admin = Actor {
        user_id: user(ADMIN),
    };
    let page = vault
        .service
        .pending_requests(
            &admin,
            TEAM,
            service::review::ReviewQuery::parse(Some(item.0.to_string()), None, None, None),
        )
        .await
        .unwrap();
    let state = page
        .requests
        .into_iter()
        .find(|state| state.agent_account_id.as_ref() == AGENT)
        .unwrap();
    serde_json::to_value(&state.access).unwrap()
}

#[tokio::test]
async fn access_reports_the_current_grant_apart_from_authority() {
    let admin = Actor {
        user_id: user(ADMIN),
    };

    // A creator grant is named with its permission.
    let vault = vault();
    let created = creator_login(&vault, 1);
    let access = reviewed_access(&vault, created).await;
    assert_eq!(access["grantPermission"], "edit");
    assert_eq!(access["status"], "usable");

    // An approval-only revoke keeps the grant: named, but not usable.
    let item = insert(
        &vault,
        2,
        HUMAN,
        ItemKind::Login,
        vec![team_edit()],
        values("u", "p"),
    );
    approved_request(&vault, item).await;
    let revision = reviewed_access(&vault, item).await["permissionRevision"]
        .as_i64()
        .unwrap();
    vault
        .service
        .revoke(
            &admin,
            TEAM,
            item,
            Ok(user(AGENT)),
            Ok(RevokeBody {
                expected_permission_revision: revision,
                scope: RevokeScope::Approval,
            }),
        )
        .await
        .unwrap();
    let access = reviewed_access(&vault, item).await;
    assert_eq!(access["grantPermission"], "edit");
    assert_eq!(access["status"], "request_access");
    assert!(access["useBasis"].is_null());

    // Removing the grant too clears it.
    let revision = access["permissionRevision"].as_i64().unwrap();
    vault
        .service
        .revoke(
            &admin,
            TEAM,
            item,
            Ok(user(AGENT)),
            Ok(RevokeBody {
                expected_permission_revision: revision,
                scope: RevokeScope::GrantAndApproval,
            }),
        )
        .await
        .unwrap();
    assert!(reviewed_access(&vault, item).await["grantPermission"].is_null());

    // A grant kept through a pending, then a denied, request is still named.
    let shared = insert(
        &vault,
        3,
        HUMAN,
        ItemKind::Login,
        vec![team_edit(), agent_grant(Permission::View)],
        values("u", "p"),
    );
    let Requested::Pending(state) = vault
        .service
        .request_access(
            call(),
            shared,
            Ok(AccessRequestBody {
                permission: Permission::Edit,
            }),
        )
        .await
        .unwrap()
    else {
        panic!("expected a pending request");
    };
    let access = reviewed_access(&vault, shared).await;
    assert_eq!(access["grantPermission"], "view");
    assert_eq!(access["status"], "pending");
    vault
        .service
        .resolve(
            &admin,
            TEAM,
            shared,
            state.request_id.unwrap(),
            Ok(ResolveRequest::Deny {
                revision: state.revision,
            }),
        )
        .await
        .unwrap();
    let access = reviewed_access(&vault, shared).await;
    assert_eq!(access["grantPermission"], "view");
    assert_eq!(access["status"], "request_access");

    // The agent sees the same field on its own hits, and nothing more.
    let hit = vault
        .service
        .search(call(), SearchQuery::parse(None, None, None))
        .await
        .unwrap()
        .items
        .into_iter()
        .find(|hit| hit.id == shared)
        .unwrap();
    let own = serde_json::to_value(&hit.access).unwrap();
    assert_eq!(own["grantPermission"], "view");
    let mut keys: Vec<_> = own.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    assert_eq!(
        keys,
        [
            "canSetTotp",
            "canUpdate",
            "grantPermission",
            "pendingRequestId",
            "permissionRevision",
            "status",
            "useBasis"
        ]
    );
}

#[tokio::test]
async fn a_reviewer_may_grant_an_admitted_agent_only_the_items_they_manage() {
    let vault = vault();
    insert(
        &vault,
        1,
        HUMAN,
        ItemKind::Login,
        vec![team_edit()],
        values("a", "b"),
    );
    insert(
        &vault,
        2,
        ADMIN,
        ItemKind::Login,
        vec![team_edit()],
        values("a", "b"),
    );
    let human = Actor {
        user_id: user(HUMAN),
    };
    let admin = Actor {
        user_id: user(ADMIN),
    };
    let ids = |page: crate::models::ItemPage| {
        page.items
            .into_iter()
            .map(|item| item.view.metadata.id.0.as_u128())
            .collect::<Vec<_>>()
    };
    let query = || crate::models::ItemQuery {
        limit: 50,
        ..Default::default()
    };

    // The member manages only what they created; the admin manages both.
    let own = vault
        .service
        .grantable_items(&human, TEAM, &user(AGENT), query())
        .await
        .unwrap();
    assert_eq!(ids(own), [1]);
    let mut all = ids(vault
        .service
        .grantable_items(&admin, TEAM, &user(AGENT), query())
        .await
        .unwrap());
    all.sort_unstable();
    assert_eq!(all, [1, 2]);

    // An unknown account, or an agent whose computer is gone, is no target.
    assert!(matches!(
        vault.service.grant_target(&admin, TEAM, &user(HUMAN)).await,
        Err(AgentError::NotFound)
    ));
    vault
        .directory
        .agent
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .computer_live = false;
    assert!(matches!(
        vault.service.grant_target(&admin, TEAM, &user(AGENT)).await,
        Err(AgentError::NotFound)
    ));
}

#[tokio::test]
async fn agent_created_item_defaults_to_owner_and_agent_only_and_owner_can_manage() {
    let vault = vault();
    let teammate_id = "macro|teammate@example.test";
    vault
        .items
        .memberships
        .lock()
        .unwrap()
        .insert(teammate_id.into(), vec![TEAM]);
    let owner = Actor {
        user_id: user(HUMAN),
    };
    let teammate = Actor {
        user_id: user(teammate_id),
    };
    let admin = Actor {
        user_id: user(ADMIN),
    };

    let operation = Uuid::now_v7();
    let create_body = || {
        serde_json::from_value(serde_json::json!({
            "operationId": operation,
            "name": "Agent Service Login",
            "secret": {"kind": "login", "username": "bot", "password": "secret"},
        }))
        .map_err(|_| AgentError::Invalid)
    };
    let Written::Created(created) = vault.service.create(call(), create_body()).await.unwrap()
    else {
        panic!("expected a new item");
    };
    let item = created.item.id;
    assert_eq!(created.item.access.use_basis, Some(UseBasis::CreatorGrant));
    assert!(created.item.access.can_update);
    assert!(created.item.access.can_set_totp);

    // Replay idempotency still returns Replayed cleanly.
    let Written::Replayed(replayed) = vault.service.create(call(), create_body()).await.unwrap()
    else {
        panic!("expected replay");
    };
    assert_eq!(replayed.item.id, item);

    // Grants contain only owner User Edit + creator Agent Edit (no Team grant).
    let stored = vault.items.records.lock().unwrap()[&item.0].clone();
    assert_eq!(stored.user_id.as_ref(), AGENT);
    assert!(
        !stored
            .grants
            .iter()
            .any(|g| matches!(g.kind, GranteeKind::Team))
    );
    assert!(stored.grants.iter().any(|g| {
        matches!(g.kind, GranteeKind::User) && g.id == HUMAN && g.permission == Permission::Edit
    }));
    assert!(stored.grants.iter().any(|g| {
        matches!(g.kind, GranteeKind::Agent) && g.id == AGENT && g.permission == Permission::Edit
    }));

    // Owner (non-admin) sees the item as private (not team-shared) and can manage/edit/view.
    let owner_view = vault.service.vault.get(&owner, TEAM, item).await.unwrap();
    assert!(!owner_view.shared_with_team);
    assert!(owner_view.can_manage);
    assert!(owner_view.can_edit);
    assert_eq!(owner_view.share_count, 1);
    assert!(owner_view.shared);
    assert_eq!(
        vault
            .service
            .vault
            .list(&owner, TEAM, "")
            .await
            .unwrap()
            .len(),
        1
    );
    let managed_page = vault
        .service
        .vault
        .list_page(
            &owner,
            TEAM,
            ItemQuery {
                managed_only: true,
                limit: 50,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(managed_page.items.len(), 1);
    assert_eq!(managed_page.items[0].view.id, item);
    assert!(managed_page.items[0].view.can_manage);
    let owner_grants = vault
        .service
        .vault
        .grants(&owner, TEAM, item)
        .await
        .unwrap();
    assert_eq!(owner_grants.len(), 1);
    assert!(matches!(owner_grants[0].kind, GranteeKind::User));
    assert_eq!(owner_grants[0].id, HUMAN);

    // Another non-admin teammate cannot view, list, edit, share, or delete by default.
    assert!(matches!(
        vault.service.vault.get(&teammate, TEAM, item).await,
        Err(Error::NotFound)
    ));
    assert!(
        vault
            .service
            .vault
            .list(&teammate, TEAM, "")
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        vault
            .service
            .vault
            .list_page(
                &teammate,
                TEAM,
                ItemQuery {
                    limit: 50,
                    ..Default::default()
                }
            )
            .await
            .unwrap()
            .items
            .is_empty()
    );
    assert!(matches!(
        vault
            .service
            .vault
            .reveal(&teammate, TEAM, item, None, false)
            .await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        vault.service.vault.grants(&teammate, TEAM, item).await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        vault
            .service
            .vault
            .share(&teammate, TEAM, item, vec![])
            .await,
        Err(Error::NotFound)
    ));
    assert!(matches!(
        vault.service.vault.delete(&teammate, TEAM, item).await,
        Err(Error::Forbidden)
    ));

    // Another agent cannot discover or request the private agent-created item.
    let other_agent = "macro|other-agent@example.test";
    assert!(!requestable(&stored, &user(other_agent)));

    // Owner can explicitly share with a teammate or the whole team later; teammate still cannot manage.
    vault
        .service
        .vault
        .share(
            &owner,
            TEAM,
            item,
            vec![Grant {
                kind: GranteeKind::User,
                id: teammate_id.into(),
                permission: Permission::Edit,
            }],
        )
        .await
        .unwrap();
    // Even after replacing grants without themselves, the owner still manages and accesses the item.
    let owner_after = vault.service.vault.get(&owner, TEAM, item).await.unwrap();
    assert!(owner_after.can_manage);
    assert!(owner_after.can_edit);
    assert!(!owner_after.shared_with_team);
    let teammate_view = vault
        .service
        .vault
        .get(&teammate, TEAM, item)
        .await
        .unwrap();
    assert!(!teammate_view.can_manage);
    assert!(teammate_view.can_edit);
    assert!(matches!(
        vault
            .service
            .vault
            .share(&teammate, TEAM, item, vec![])
            .await,
        Err(Error::Forbidden)
    ));
    assert!(matches!(
        vault.service.vault.delete(&teammate, TEAM, item).await,
        Err(Error::Forbidden)
    ));

    // Owner can clear all human grants (shared=false, share_count=0) and still manage/view/edit.
    vault
        .service
        .vault
        .share(&owner, TEAM, item, vec![])
        .await
        .unwrap();
    let private_view = vault.service.vault.get(&owner, TEAM, item).await.unwrap();
    assert!(!private_view.shared);
    assert_eq!(private_view.share_count, 0);
    assert!(!private_view.shared_with_team);
    assert!(private_view.can_manage);
    assert!(private_view.can_edit);
    // Agent grant is preserved through human sharing.
    assert_eq!(
        vault
            .service
            .disclose(call(), item, disclose_password())
            .await
            .unwrap()
            .value
            .0,
        "secret"
    );

    // Owner can revoke their agent and receives reviewer notifications if the agent re-requests.
    vault
        .service
        .revoke(
            &owner,
            TEAM,
            item,
            Ok(user(AGENT)),
            Ok(RevokeBody {
                expected_permission_revision: 0,
                scope: RevokeScope::GrantAndApproval,
            }),
        )
        .await
        .unwrap();
    let Requested::Pending(pending) = vault
        .service
        .request_access(
            call(),
            item,
            Ok(AccessRequestBody {
                permission: Permission::View,
            }),
        )
        .await
        .unwrap()
    else {
        panic!("expected pending request");
    };
    let reviewers = vault
        .agents
        .events
        .lock()
        .unwrap()
        .last()
        .unwrap()
        .reviewers
        .clone();
    assert!(reviewers.iter().any(|r| r.as_ref() == HUMAN));
    assert!(reviewers.iter().any(|r| r.as_ref() == ADMIN));
    let owner_pending = vault
        .service
        .pending_requests(
            &owner,
            TEAM,
            service::review::ReviewQuery::parse(None, None, None, None),
        )
        .await
        .unwrap();
    assert_eq!(owner_pending.requests.len(), 1);
    assert_eq!(owner_pending.requests[0].item_id, item);
    vault
        .service
        .resolve(
            &owner,
            TEAM,
            item,
            pending.request_id.unwrap(),
            Ok(ResolveRequest::Approve {
                revision: pending.revision,
                permission: Permission::Edit,
            }),
        )
        .await
        .unwrap();

    // Team admin can recover and manage even after the owner leaves the team.
    vault.items.memberships.lock().unwrap().remove(HUMAN);
    assert!(matches!(
        vault.service.vault.get(&owner, TEAM, item).await,
        Err(Error::NotFound)
    ));
    let admin_view = vault.service.vault.get(&admin, TEAM, item).await.unwrap();
    assert!(admin_view.can_manage);
    assert!(admin_view.can_edit);
    assert_eq!(
        vault
            .service
            .vault
            .reveal(&admin, TEAM, item, None, false)
            .await
            .unwrap()
            .values
            .password
            .0,
        "secret"
    );

    // Re-add owner and confirm owner can delete an item their agent created.
    vault
        .items
        .memberships
        .lock()
        .unwrap()
        .insert(HUMAN.into(), vec![TEAM]);
    vault
        .service
        .vault
        .delete(&owner, TEAM, item)
        .await
        .unwrap();
    assert!(matches!(
        vault.service.vault.get(&owner, TEAM, item).await,
        Err(Error::NotFound)
    ));
}
