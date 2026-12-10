use chrono::{TimeZone, Utc};

use super::*;
use agent_permissions_core::model::{
    MatchedLevel, PermissionState, PolicyEntry, SessionEntry, SetBy, Target,
};
use agent_permissions_core::ports::Catalog;
use agent_permissions_core::resolve::{PolicyIndex, resolve_method};

#[test]
fn real_sdk_methods_resolve_and_unknown_ones_are_denied() {
    let catalog = embedded().unwrap();
    let rename = MethodKey::parse("Task.rename").unwrap();
    let class = catalog.method(&rename).unwrap();
    assert_eq!((class.entity.as_str(), class.kind), ("tasks", Kind::Write));

    let entries = [PolicyEntry {
        target: Target::EntityKind {
            entity: EntityName::parse("tasks").unwrap(),
            kind: Kind::Write,
        },
        state: PermissionState::Ask,
        set_by: SetBy::Person,
        updated_at: Utc.with_ymd_and_hms(2026, 12, 4, 12, 0, 0).unwrap(),
    }];
    let policy = PolicyIndex::new(&entries);
    let session = [SessionEntry {
        method: MethodKey::parse("tasks.create").unwrap(),
        state: PermissionState::Allow,
    }];
    let resolve = |method| {
        let resolution = resolve_method(&catalog, &policy, &session, method);
        (resolution.state, resolution.matched)
    };

    assert_eq!(
        resolve("Task.rename"),
        (PermissionState::Ask, MatchedLevel::EntityKind)
    );
    assert_eq!(
        resolve("tasks.create"),
        (PermissionState::Allow, MatchedLevel::Session)
    );
    for unknown in ["tasks.explode", "Task.client", "macro._client.get", "fetch"] {
        assert_eq!(
            resolve(unknown),
            (PermissionState::Deny, MatchedLevel::UnknownMethod),
            "{unknown}"
        );
    }
}

#[test]
fn the_catalog_served_is_the_kind_tables_own() {
    let table = sdk_catalog::embedded().unwrap();
    let catalog = from_table(table).unwrap();

    let served = serde_json::json!({
        "kinds": ["read", "write", "send", "delete"],
        "entities": catalog.entities(),
    });
    assert_eq!(served, serde_json::to_value(table.catalog()).unwrap());
    assert!(catalog.entities().len() > 10);
}
