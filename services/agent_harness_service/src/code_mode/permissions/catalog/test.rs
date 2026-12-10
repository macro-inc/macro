use super::*;

fn catalog() -> KindTableCatalog {
    KindTableCatalog(sdk_catalog::embedded().unwrap())
}

#[test]
fn a_request_making_member_is_described_from_the_table() {
    let info = catalog().describe(&"Task.rename".into()).unwrap();
    assert_eq!(info.method.as_str(), "Task.rename");
    assert_eq!(info.entity, "tasks");
    assert_eq!(info.entity_label, catalog().entity_label("tasks").unwrap());
    assert_eq!(info.kind, Kind::Write);
    assert!(!info.summary.is_empty());
}

#[test]
fn selectors_and_unknown_members_need_no_permission_and_are_not_described() {
    assert_eq!(catalog().describe(&"tasks.byId".into()), None);
    assert_eq!(catalog().describe(&"Task.fly".into()), None);
}

#[test]
fn a_target_covers_the_members_of_its_entity_and_kind() {
    let catalog = catalog();
    let writes = catalog.methods(&Target::EntityKind {
        entity: "tasks".into(),
        kind: Kind::Write,
    });
    assert!(
        writes
            .iter()
            .any(|info| info.method.as_str() == "Task.rename")
    );
    assert!(
        writes
            .iter()
            .all(|info| info.entity == "tasks" && info.kind == Kind::Write)
    );
    let every_write = catalog.methods(&Target::Kind { kind: Kind::Write });
    assert!(every_write.len() > writes.len());
    assert_eq!(
        catalog
            .methods(&Target::Method {
                method: "Task.rename".into()
            })
            .len(),
        1
    );
}
