use super::fake::{FakeCatalog, FakePolicies};
use super::*;
use serde_json::json;
use std::sync::Arc;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|owner@example.com").expect("user id")
}

fn agent() -> BotId {
    BotId::new_from_uuid(Uuid::from_u128(0xa6e7))
}

fn session() -> AgentSessionId {
    AgentSessionId::new_from_uuid(Uuid::from_u128(0x5e55))
}

fn method(key: &str) -> Target {
    Target::Method { method: key.into() }
}

#[test]
fn target_json_is_the_contract_shape() {
    let cases = [
        (json!({"kind": "send"}), Target::Kind { kind: Kind::Send }),
        (
            json!({"entity": "crm", "kind": "read"}),
            Target::EntityKind {
                entity: "crm".into(),
                kind: Kind::Read,
            },
        ),
        (json!({"method": "Task.rename"}), method("Task.rename")),
    ];
    for (wire, target) in cases {
        assert_eq!(serde_json::to_value(&target).expect("serialize"), wire);
        assert_eq!(
            serde_json::from_value::<Target>(wire).expect("deserialize"),
            target
        );
    }
}

#[test]
fn malformed_targets_say_what_a_target_is() {
    for wire in [
        json!({}),
        json!({"entity": "crm"}),
        json!({"method": "Task.rename", "kind": "write"}),
    ] {
        let error = serde_json::from_value::<Target>(wire)
            .expect_err("malformed")
            .to_string();
        assert!(
            error.contains("{ kind }, { entity, kind } or { method }"),
            "{error}"
        );
    }
    assert!(serde_json::from_value::<Target>(json!({"kind": "erase"})).is_err());
    assert!(serde_json::from_value::<Target>(json!({"kind": "read", "extra": 1})).is_err());
}

#[test]
fn states_order_by_strictness() {
    assert!(PermissionState::Allow < PermissionState::Ask);
    assert!(PermissionState::Ask < PermissionState::Deny);
    assert_eq!(
        serde_json::to_value(Level::EntityKind).expect("serialize"),
        json!("entity_kind")
    );
}

#[tokio::test]
async fn fake_resolves_most_specific_first() {
    let catalog: Arc<dyn MethodCatalog> = Arc::new(FakeCatalog::sample());
    let policies = FakePolicies::new(catalog);
    let (user, agent, session) = (user(), agent(), session());
    policies.set(
        &user,
        agent,
        Target::Kind { kind: Kind::Send },
        PermissionState::Ask,
    );
    policies.set(
        &user,
        agent,
        Target::EntityKind {
            entity: "tasks".into(),
            kind: Kind::Write,
        },
        PermissionState::Deny,
    );
    policies.set(&user, agent, method("tasks.create"), PermissionState::Allow);
    policies
        .allow_for_session(session, &["email.send".into()])
        .await
        .expect("allow");
    assert_eq!(
        policies.session_state(session, &"email.send".into()),
        Some(PermissionState::Allow)
    );

    let keys: Vec<MethodKey> = [
        "email.send",
        "Draft.send",
        "Task.rename",
        "tasks.create",
        "tasks.list",
        "nope.x",
    ]
    .into_iter()
    .map(MethodKey::from)
    .collect();
    let resolved = policies
        .resolve(&user, agent, session, &keys)
        .await
        .expect("resolve");
    let got: Vec<_> = resolved.iter().map(|r| (r.state, r.level)).collect();
    assert_eq!(
        got,
        [
            (PermissionState::Allow, Level::Session),
            (PermissionState::Ask, Level::Kind),
            (PermissionState::Deny, Level::EntityKind),
            (PermissionState::Allow, Level::Method),
            (PermissionState::Allow, Level::Default),
            (PermissionState::Deny, Level::Unknown),
        ]
    );
}

#[tokio::test]
async fn fake_tighten_refuses_looser_entries_and_sets_nothing() {
    let catalog: Arc<dyn MethodCatalog> = Arc::new(FakeCatalog::sample());
    let policies = FakePolicies::new(catalog);
    let (user, agent) = (user(), agent());
    policies.set(
        &user,
        agent,
        Target::Kind { kind: Kind::Send },
        PermissionState::Ask,
    );
    let error = policies
        .tighten(
            &user,
            agent,
            &[
                (Target::Kind { kind: Kind::Delete }, PermissionState::Deny),
                (Target::Kind { kind: Kind::Send }, PermissionState::Allow),
            ],
        )
        .await
        .expect_err("looser");
    assert!(matches!(error, PermissionsError::NotStricter { .. }));
    assert_eq!(
        policies
            .view(&user, agent)
            .await
            .expect("view")
            .entries
            .len(),
        1
    );

    let view = policies
        .tighten(
            &user,
            agent,
            &[(Target::Kind { kind: Kind::Delete }, PermissionState::Deny)],
        )
        .await
        .expect("tighten");
    assert!(
        view.entries
            .iter()
            .any(|e| e.target == Target::Kind { kind: Kind::Delete }
                && e.state == PermissionState::Deny
                && e.set_by == SetBy::Agent)
    );
}
