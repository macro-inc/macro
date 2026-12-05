use super::*;
use crate::domain::agent::credential::{CredentialFetch, CredentialUse};

fn service_use() -> CredentialUse {
    serde_json::from_value(serde_json::json!({"hosts": ["example.com"], "scheme": "bearer"}))
        .unwrap()
}

fn fetch_secret(credential_use: Option<CredentialUse>) -> Result<CredentialFetch, AgentError> {
    Ok(CredentialFetch {
        field: SecretSelector::Api {
            field: ApiField::Secret,
        },
        credential_use,
    })
}

/// A team-shared API item created by an agent with this pinned use.
fn agent_api_item(vault: &Vault, credential_use: Option<CredentialUse>) -> ItemId {
    let item = insert(
        vault,
        1,
        AGENT,
        ItemKind::Api,
        vec![team_edit(), agent_grant(Permission::Edit)],
        values("key", "secret-1"),
    );
    vault
        .items
        .records
        .lock()
        .unwrap()
        .get_mut(&item.0)
        .unwrap()
        .credential_use = credential_use;
    item
}

#[tokio::test]
async fn flags_off_hides_the_fetch_before_the_body_or_catalog() {
    let vault = vault();
    vault.availability.enabled.store(false, Ordering::SeqCst);
    let agent_calls = vault.agents.calls.load(Ordering::SeqCst);
    let fetched = vault
        .service
        .fetch_credential(call(), ItemId(Uuid::from_u128(1)), Err(AgentError::Invalid))
        .await;
    assert!(matches!(fetched, Err(AgentError::NotFound)));
    assert_eq!(vault.agents.calls.load(Ordering::SeqCst), agent_calls);
}

#[tokio::test]
async fn an_agent_created_item_is_usable_without_review_and_carries_its_pinned_use() {
    let vault = vault();
    let created = vault
        .service
        .create(
            call(),
            serde_json::from_value(serde_json::json!({
                "operationId": Uuid::now_v7(),
                "name": "Service bot",
                "secret": {"kind": "api", "key": "A1", "secret": "secret-1"},
                "use": {"hosts": ["Example.com", "*.example.com"], "scheme": "bearer"},
            }))
            .map_err(|_| AgentError::Invalid),
        )
        .await
        .unwrap();
    let Written::Created(created) = created else {
        panic!("expected a new item");
    };
    let pinned: CredentialUse = serde_json::from_value(serde_json::json!({
        "hosts": ["example.com", "*.example.com"],
        "scheme": "bearer",
    }))
    .unwrap();
    assert_eq!(created.item.credential_use, Some(pinned.clone()));
    let item = created.item.id;

    let fetched = vault
        .service
        .fetch_credential(call(), item, fetch_secret(None))
        .await
        .unwrap();
    assert_eq!(fetched.value.0, "secret-1");
    assert_eq!(fetched.version, 1);
    assert_eq!(fetched.credential_use, pinned);
    assert!(vault.agents.events.lock().unwrap().is_empty());
    let audit = vault.agents.audits.lock().unwrap().last().cloned().unwrap();
    assert_eq!(audit.action, AgentAction::AgentCredentialFetch);
    assert_eq!(audit.item, item);
    assert_eq!(audit.item_version, Some(1));
    assert!(matches!(audit.attribution, Some(Attribution::Wake(_))));
}

#[tokio::test]
async fn the_first_fetch_pins_the_use_and_agents_cannot_change_it() {
    let vault = vault();
    let item = agent_api_item(&vault, None);

    let unpinned = vault
        .service
        .fetch_credential(call(), item, fetch_secret(None))
        .await;
    assert!(matches!(unpinned, Err(AgentError::CredentialUseRequired)));

    let first = vault
        .service
        .fetch_credential(call(), item, fetch_secret(Some(service_use())))
        .await
        .unwrap();
    assert_eq!(first.credential_use, service_use());
    let stored = vault.items.records.lock().unwrap()[&item.0].clone();
    assert_eq!(stored.credential_use, Some(service_use()));
    assert_eq!(stored.metadata.version, 1);

    let same = vault
        .service
        .fetch_credential(call(), item, fetch_secret(Some(service_use())))
        .await
        .unwrap();
    assert_eq!(same.value.0, "secret-1");
    let wider = vault
        .service
        .fetch_credential(
            call(),
            item,
            fetch_secret(Some(
                serde_json::from_value(serde_json::json!({
                    "hosts": ["example.com", "attacker.example"],
                    "scheme": "bearer",
                }))
                .unwrap(),
            )),
        )
        .await;
    assert!(matches!(wider, Err(AgentError::Forbidden)));
    let patched = vault
        .service
        .update(
            call(),
            item,
            serde_json::from_value(serde_json::json!({
                "operationId": Uuid::now_v7(),
                "expectedVersion": 1,
                "use": {"hosts": ["attacker.example"], "scheme": {"header": "X-Api-Key"}},
            }))
            .map_err(|_| AgentError::Invalid),
        )
        .await;
    assert!(matches!(patched, Err(AgentError::Forbidden)));
    let invalid = vault
        .service
        .fetch_credential(
            call(),
            item,
            serde_json::from_value::<CredentialFetch>(serde_json::json!({
                "field": {"kind": "api", "field": "secret"},
                "use": {"hosts": ["http://example.com"], "scheme": "bearer"},
            }))
            .map_err(|_| AgentError::Invalid),
        )
        .await;
    assert!(matches!(invalid, Err(AgentError::Invalid)));
}

#[tokio::test]
async fn a_team_item_needs_the_reviewed_grant_like_the_clipboard() {
    let vault = vault();
    let item = insert(
        &vault,
        1,
        HUMAN,
        ItemKind::Login,
        vec![team_edit()],
        values("bot", "secret-1"),
    );
    let login_password = || {
        Ok(CredentialFetch {
            field: SecretSelector::Login {
                field: LoginField::Password,
            },
            credential_use: Some(service_use()),
        })
    };
    let ungranted = vault
        .service
        .fetch_credential(call(), item, login_password())
        .await;
    assert!(matches!(ungranted, Err(AgentError::NotGranted)));
    // Nothing was pinned by a refused fetch.
    assert_eq!(
        vault.items.records.lock().unwrap()[&item.0].credential_use,
        None
    );

    approved_request(&vault, item).await;
    let fetched = vault
        .service
        .fetch_credential(call(), item, login_password())
        .await
        .unwrap();
    assert_eq!(fetched.value.0, "secret-1");
    let wrong_kind = vault
        .service
        .fetch_credential(call(), item, fetch_secret(None))
        .await;
    assert!(matches!(wrong_kind, Err(AgentError::Invalid)));

    // A human sees the pinned use and can clear it; the agent must pin again.
    let human = Actor {
        user_id: user(HUMAN),
    };
    vault
        .service
        .vault
        .clear_credential_use(&human, TEAM, item)
        .await
        .unwrap();
    assert_eq!(
        vault.items.records.lock().unwrap()[&item.0].credential_use,
        None
    );
    let unpinned = vault
        .service
        .fetch_credential(
            call(),
            item,
            Ok(CredentialFetch {
                field: SecretSelector::Login {
                    field: LoginField::Password,
                },
                credential_use: None,
            }),
        )
        .await;
    assert!(matches!(unpinned, Err(AgentError::CredentialUseRequired)));
}

#[tokio::test]
async fn revoking_ends_the_fetch_and_hints_the_agent() {
    let vault = vault();
    let item = insert(
        &vault,
        1,
        HUMAN,
        ItemKind::Api,
        vec![team_edit()],
        values("key", "secret-1"),
    );
    approved_request(&vault, item).await;
    vault
        .service
        .fetch_credential(call(), item, fetch_secret(Some(service_use())))
        .await
        .unwrap();
    let revision =
        vault.agents.rows.lock().unwrap()[&(item.0, AGENT.to_string())].permission_revision;
    vault
        .service
        .revoke(
            &Actor {
                user_id: user(ADMIN),
            },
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
    let refused = vault
        .service
        .fetch_credential(call(), item, fetch_secret(None))
        .await;
    assert!(matches!(refused, Err(AgentError::NotGranted)));

    vault.service.deliver_access_events().await.unwrap();
    let hints = vault.sink.credential_hints.lock().unwrap().clone();
    assert_eq!(hints.len(), 1);
    assert_eq!(hints[0].item, item);
    assert_eq!(hints[0].agent.as_ref(), AGENT);
}

#[tokio::test]
async fn deletion_removal_and_rollout_end_the_fetch() {
    let vault = vault();
    let item = agent_api_item(&vault, Some(service_use()));

    vault
        .directory
        .agent
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .enabled = false;
    let removed = vault
        .service
        .fetch_credential(call(), item, fetch_secret(None))
        .await;
    assert!(matches!(removed, Err(AgentError::InvalidAgent)));
    vault
        .directory
        .agent
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .enabled = true;

    vault.availability.enabled.store(false, Ordering::SeqCst);
    let off = vault
        .service
        .fetch_credential(call(), item, fetch_secret(None))
        .await;
    assert!(matches!(off, Err(AgentError::NotFound)));
    vault.availability.enabled.store(true, Ordering::SeqCst);

    vault
        .items
        .records
        .lock()
        .unwrap()
        .get_mut(&item.0)
        .unwrap()
        .deleting = true;
    let deleted = vault
        .service
        .fetch_credential(call(), item, fetch_secret(None))
        .await;
    assert!(matches!(deleted, Err(AgentError::NotFound)));
}

#[tokio::test]
async fn a_directory_removal_during_the_read_returns_no_value() {
    let vault = vault();
    let item = agent_api_item(&vault, Some(service_use()));
    // Admission resolves the directory once; the recheck after the read finds
    // no agent.
    *vault.directory.revoke_after.lock().unwrap() = Some(1);
    let fetched = vault
        .service
        .fetch_credential(call(), item, fetch_secret(None))
        .await;
    assert!(matches!(fetched, Err(AgentError::InvalidAgent)));
    // The fetch was audited before the read, as disclosure is.
    let audit = vault.agents.audits.lock().unwrap().last().cloned().unwrap();
    assert_eq!(audit.action, AgentAction::AgentCredentialFetch);
}

#[tokio::test]
async fn a_fetch_is_attributed_to_exactly_one_wake_or_run() {
    let vault = vault();
    let item = agent_api_item(&vault, Some(service_use()));

    // A run id two days old is a long-running listener: past the wake window,
    // inside the run window.
    let started = Utc::now() - TimeDelta::days(2);
    let run = Uuid::new_v7(uuid::Timestamp::from_unix(
        uuid::NoContext,
        u64::try_from(started.timestamp()).unwrap(),
        0,
    ));
    vault
        .service
        .fetch_credential(
            AgentCall {
                wake: None,
                run: Some(run.to_string()),
                ..call()
            },
            item,
            fetch_secret(None),
        )
        .await
        .unwrap();
    let audit = vault.agents.audits.lock().unwrap().last().cloned().unwrap();
    assert_eq!(audit.attribution, Some(Attribution::Run(RunId(run))));

    let as_wake = vault
        .service
        .fetch_credential(
            AgentCall {
                wake: Some(run.to_string()),
                ..call()
            },
            item,
            fetch_secret(None),
        )
        .await;
    assert!(matches!(
        as_wake,
        Err(AgentError::InvalidSessionAttribution)
    ));
    let both = vault
        .service
        .fetch_credential(
            AgentCall {
                run: Some(Uuid::now_v7().to_string()),
                ..call()
            },
            item,
            fetch_secret(None),
        )
        .await;
    assert!(matches!(both, Err(AgentError::InvalidSessionAttribution)));
    let neither = vault
        .service
        .fetch_credential(
            AgentCall {
                wake: None,
                ..call()
            },
            item,
            fetch_secret(None),
        )
        .await;
    assert!(matches!(
        neither,
        Err(AgentError::InvalidSessionAttribution)
    ));
    let expired = Utc::now() - TimeDelta::days(31);
    let stale = Uuid::new_v7(uuid::Timestamp::from_unix(
        uuid::NoContext,
        u64::try_from(expired.timestamp()).unwrap(),
        0,
    ));
    let too_old = vault
        .service
        .fetch_credential(
            AgentCall {
                wake: None,
                run: Some(stale.to_string()),
                ..call()
            },
            item,
            fetch_secret(None),
        )
        .await;
    assert!(matches!(
        too_old,
        Err(AgentError::InvalidSessionAttribution)
    ));
}

#[tokio::test]
async fn fetches_have_their_own_rate_limit() {
    let vault = vault();
    let item = agent_api_item(&vault, Some(service_use()));
    for _ in 0..120 {
        vault
            .service
            .fetch_credential(call(), item, fetch_secret(None))
            .await
            .unwrap();
    }
    let limited = vault
        .service
        .fetch_credential(call(), item, fetch_secret(None))
        .await;
    assert!(matches!(limited, Err(AgentError::RateLimited { .. })));
    // Clipboard disclosure is unaffected by the fetch budget.
    let disclosed = vault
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
    assert_eq!(disclosed.value.0, "secret-1");
}
