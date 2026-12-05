use super::*;

#[test]
fn targets_arrive_in_exactly_one_of_three_shapes() {
    let parse = |json: &str| serde_json::from_str::<Target>(json);

    assert_eq!(
        parse(r#"{"kind":"send"}"#).unwrap(),
        Target::Kind { kind: Kind::Send }
    );
    assert_eq!(
        parse(r#"{"entity":"agent_sessions","kind":"delete"}"#).unwrap(),
        Target::EntityKind {
            entity: EntityName::parse("agent_sessions").unwrap(),
            kind: Kind::Delete,
        }
    );
    assert_eq!(
        parse(r#"{"method":"Document.access.grant"}"#).unwrap(),
        Target::Method {
            method: MethodKey::parse("Document.access.grant").unwrap(),
        }
    );

    for refused in [
        r#"{"kind":"send","method":"messages.send"}"#,
        r#"{"entity":"crm"}"#,
        r#"{"kind":"create"}"#,
        r#"{"method":"send"}"#,
        r#"{"method":"Task.rename","extra":1}"#,
        r#"{"entity":"Crm","kind":"read"}"#,
        r#"{}"#,
    ] {
        assert!(parse(refused).is_err(), "{refused}");
    }
}

#[test]
fn targets_serialize_in_the_shape_they_arrive_in() {
    for json in [
        r#"{"kind":"read"}"#,
        r#"{"entity":"crm","kind":"read"}"#,
        r#"{"method":"Task.rename"}"#,
    ] {
        let target: Target = serde_json::from_str(json).unwrap();
        assert_eq!(serde_json::to_string(&target).unwrap(), json);
    }
}

#[test]
fn stored_targets_read_back_as_written() {
    let targets = [
        Target::Kind { kind: Kind::Write },
        Target::EntityKind {
            entity: EntityName::parse("crm-merges").unwrap(),
            kind: Kind::Read,
        },
        Target::Method {
            method: MethodKey::parse("tasks.create").unwrap(),
        },
    ];
    for target in targets {
        let key = target.key();
        assert_eq!(
            Target::from_stored(target.target_type(), &key),
            Some(target.clone()),
            "{key}"
        );
    }

    assert_eq!(Target::Kind { kind: Kind::Send }.key(), "send");
    assert_eq!(
        Target::from_stored(TargetType::EntityKind, "crm:send:x"),
        None
    );
    assert_eq!(Target::from_stored(TargetType::Kind, "crm:send"), None);
    assert_eq!(Target::from_stored(TargetType::Method, "Task."), None);
}

#[test]
fn names_have_the_sdk_shape() {
    assert!(MethodKey::parse("Task.rename").is_ok());
    assert!(MethodKey::parse("Document.access.grant").is_ok());
    for refused in [
        "rename",
        "Task.",
        ".rename",
        "Task..rename",
        "Task.re-name",
        "Task.rename()",
    ] {
        assert!(MethodKey::parse(refused).is_err(), "{refused}");
    }
    assert!(MethodKey::parse(&format!("A.{}", "b".repeat(MAX_NAME_LEN))).is_err());

    assert!(EntityName::parse("agent_sessions").is_ok());
    for refused in ["Tasks", "-tasks", "tasks.x", "1tasks", ""] {
        assert!(EntityName::parse(refused).is_err(), "{refused}");
    }
}

#[test]
fn states_order_from_loosest_to_strictest() {
    assert!(PermissionState::Allow < PermissionState::Ask);
    assert!(PermissionState::Ask < PermissionState::Deny);
}
