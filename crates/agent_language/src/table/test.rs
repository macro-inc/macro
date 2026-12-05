use std::collections::BTreeMap;

use super::*;

fn table() -> KindTable {
    let json = serde_json::json!({
        "version": 1,
        "sdk": "test",
        "context": { "macro": { "object": ["macro"] } },
        "receivers": {
            "macro": { "entity": "me", "members": {
                "tasks": { "prop": { "kind": { "object": ["tasks"] } } },
                "_client": "hidden"
            } },
            "tasks": { "entity": "tasks", "members": {
                "similar": { "call": { "returns": { "promise": { "list": { "shape": "SimilarTask" } } }, "request": true, "hint": "read" } },
                "all": { "call": { "returns": { "stream": { "oneOf": [
                    { "record": { "entity": { "object": ["Task"] } } },
                    { "record": { "entity": { "object": ["tasks"] }, "channel": { "object": ["macro"] } } }
                ] } }, "request": true, "hint": "read" } },
                "mixed": { "call": { "returns": { "oneOf": ["data", { "object": ["Task"] }] }, "request": false } }
            } },
            "Task": { "class": "Task", "entity": "tasks", "members": {
                "id": { "prop": { "kind": "data" } },
                "rename": { "call": { "returns": { "promise": "data" }, "request": true, "hint": "write", "declaredIn": "Document" } },
                "toJSON": "hidden"
            } }
        },
        "types": {
            "Task": { "object": ["Task"] },
            "SimilarTask": { "record": { "task": { "object": ["Task"] }, "name": "data" } }
        },
        "images": ["Task"],
        "errorFields": ["status", "data"],
        "entities": [{ "entity": "tasks", "label": "Tasks", "description": "Tasks." }]
    });
    KindTable::from_json(&json.to_string()).unwrap()
}

fn task() -> Kind {
    Kind::obj(["Task"]).unwrap()
}

#[test]
fn lookups_resolve_kinds_and_shapes() {
    let table = table();
    let mut view = TableView::new(&table);

    let Member::Call(rename) = view.lookup("Task", "rename") else {
        panic!("Task.rename is a call");
    };
    assert_eq!(rename.returns, Kind::promise(Kind::Data));
    assert_eq!(rename.hint, Some(Hint::Write));
    assert_eq!(rename.declared_in.as_deref(), Some("Document"));

    let Member::Call(similar) = view.lookup("tasks", "similar") else {
        panic!("tasks.similar is a call");
    };
    let record = Kind::record(BTreeMap::from([("task".to_string(), task())]));
    assert_eq!(similar.returns, Kind::promise(Kind::list(record.clone())));
    assert_eq!(view.type_kind("SimilarTask"), Some(record));
    assert_eq!(view.type_kind("Task"), Some(task()));
    assert_eq!(view.type_kind("Nothing"), None);

    assert_eq!(view.lookup("macro", "_client"), Member::Hidden);
    assert_eq!(view.lookup("Task", "toString"), Member::Absent);
    assert_eq!(view.context("macro"), Kind::obj(["macro"]));
    assert!(view.is_image("Task"));
    assert_eq!(
        view.error_fields(),
        ["status".to_string(), "data".to_string()]
    );
    assert_eq!(view.usable_members("macro"), vec!["tasks"]);
}

#[test]
fn one_of_is_the_loaders_join_or_opaque() {
    let table = table();
    let mut view = TableView::new(&table);

    let Member::Call(all) = view.lookup("tasks", "all") else {
        panic!("tasks.all is a call");
    };
    let hit = Kind::record(BTreeMap::from([
        ("entity".to_string(), Kind::obj(["Task", "tasks"]).unwrap()),
        ("channel".to_string(), Kind::obj(["macro"]).unwrap()),
    ]));
    assert_eq!(all.returns, Kind::stream(hit));

    let Member::Call(mixed) = view.lookup("tasks", "mixed") else {
        panic!("tasks.mixed is a call");
    };
    assert_eq!(mixed.returns, Kind::Opaque);
    assert_eq!(table.warnings().len(), 1);
}
