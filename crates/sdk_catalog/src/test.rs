use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;

fn table() -> &'static KindTable {
    match embedded() {
        Ok(table) => table,
        Err(error) => panic!("the embedded kind table doesn't load: {error}"),
    }
}

/// A minimal valid table, as JSON, for the loader's checks.
fn small() -> serde_json::Value {
    json!({
        "version": 1,
        "sdk": "test",
        "context": { "macro": { "object": ["macro"] } },
        "receivers": {
            "macro": {
                "entity": "me",
                "members": {
                    "tasks": { "prop": { "kind": { "object": ["tasks"] } } },
                    "_client": "hidden"
                }
            },
            "tasks": {
                "entity": "tasks",
                "members": {
                    "byId": { "call": { "returns": { "object": ["Task"] }, "request": false } },
                    "create": { "call": { "returns": { "promise": { "object": ["Task"] } }, "request": true, "hint": "write", "summary": "Create a task." } }
                }
            },
            "Task": {
                "class": "Task",
                "extends": "Document",
                "entity": "tasks",
                "members": {
                    "id": { "prop": { "kind": "data" } },
                    "rename": { "call": { "returns": { "promise": "data" }, "request": true, "hint": "write", "declaredIn": "Document" } },
                    "toJSON": "hidden"
                }
            }
        },
        "types": { "Task": { "object": ["Task"] }, "TaskHit": { "record": { "task": { "object": ["Task"] } } } },
        "images": ["Task"],
        "errorFields": ["status"],
        "entities": [ { "entity": "tasks", "label": "Tasks", "description": "Tasks." } ]
    })
}

fn load(value: &serde_json::Value) -> Result<KindTable, KindTableError> {
    KindTable::from_json(&value.to_string())
}

#[test]
fn the_embedded_table_loads_and_covers_the_sdk() {
    let table = table();
    assert!(!table.sdk().is_empty());
    assert!(table.data().receivers.len() > 150);
    assert!(table.permission_members().count() > 1000);
    assert!(table.entities().len() > 40);
    assert_eq!(
        table.data().context.get("execution"),
        Some(&Kind::Object(vec!["CodeExecution".to_owned()]))
    );
}

#[test]
fn the_embedded_table_round_trips_through_json() {
    let data = table().data();
    let text = serde_json::to_string(data).unwrap_or_default();
    assert_eq!(
        load(&serde_json::from_str(&text).unwrap_or_default()).map(|t| t.data().clone()),
        Ok(data.clone())
    );
}

#[test]
fn lookup_answers_like_the_grammar_reads_the_table() {
    let table = table();
    let Lookup::Call(rename) = table.lookup("Task", "rename") else {
        panic!("Task.rename is a call");
    };
    assert_eq!(rename.declared_in.as_deref(), Some("Document"));
    assert_eq!(rename.hint, Some(Hint::Write));
    assert!(rename.request);
    assert_eq!(rename.returns, Kind::Promise(Box::new(Kind::Data)));

    let Lookup::Call(by_id) = table.lookup("tasks", "byId") else {
        panic!("tasks.byId is a call");
    };
    assert!(!by_id.request);
    assert_eq!(by_id.returns, Kind::Object(vec!["Task".to_owned()]));

    let Lookup::Call(name) = table.lookup("Document", "name") else {
        panic!("Document.name is a lazy field");
    };
    assert!(name.lazy);
    assert_eq!(name.hint, Some(Hint::Read));

    assert!(matches!(table.lookup("Task", "access"), Lookup::Prop(_)));
    assert_eq!(table.lookup("Task", "client"), Lookup::Hidden);
    assert_eq!(table.lookup("macro", "_client"), Lookup::Hidden);
    assert_eq!(table.lookup("Task", "noSuchMember"), Lookup::Absent);
    assert_eq!(table.lookup("NoSuchReceiver", "id"), Lookup::Absent);
}

#[test]
fn members_are_found_by_key_with_their_entity() {
    let table = table();
    let grant = table.member("Document.access.grant");
    assert_eq!(
        grant.map(|found| (found.receiver, found.name, found.entity)),
        Some(("Document.access", "grant", "documents"))
    );
    assert_eq!(
        grant.and_then(|found| found.member.hint()),
        Some(Hint::Delete)
    );
    assert_eq!(
        table.member("Task.rename").map(|found| found.entity),
        Some("tasks")
    );
    assert_eq!(table.member("Task.nope"), None);

    assert_eq!(
        table.class_member("Task", "rename").map(|found| found.key),
        Some("Task.rename")
    );
    // `tasks` is a namespace, not a class.
    assert_eq!(table.class_member("tasks", "create"), None);
}

#[test]
fn members_are_listed_by_entity_and_hint() {
    let writes: Vec<&str> = table()
        .members_by("tasks", Hint::Write)
        .iter()
        .map(|found| found.key)
        .collect();
    assert!(writes.contains(&"Task.rename"));
    assert!(writes.contains(&"tasks.create"));
    assert!(!writes.contains(&"Task.name"));
    assert!(!writes.contains(&"tasks.byId"));
}

#[test]
fn entities_carry_labels() {
    let table = table();
    assert_eq!(
        table
            .entity("account_managers")
            .map(|entity| entity.label.as_str()),
        Some("Account managers")
    );
    assert_eq!(
        table.entity("crm").map(|entity| entity.label.as_str()),
        Some("CRM")
    );
    assert_eq!(table.entity("core"), None);
}

#[test]
fn the_catalog_lists_what_a_policy_can_name() {
    let catalog = table().catalog();
    assert_eq!(
        catalog.kinds,
        vec![Hint::Read, Hint::Write, Hint::Send, Hint::Delete]
    );
    let tasks = catalog
        .entities
        .iter()
        .find(|entity| entity.entity == "tasks");
    let methods: Vec<(&str, Hint)> = tasks
        .map(|entity| {
            entity
                .methods
                .iter()
                .map(|method| (method.method.as_str(), method.kind))
                .collect()
        })
        .unwrap_or_default();
    assert!(methods.contains(&("Task.rename", Hint::Write)));
    assert!(methods.contains(&("tasks.create", Hint::Write)));
    // Selectors make no request, so no policy names them.
    assert!(!methods.iter().any(|(method, _)| *method == "tasks.byId"));
    for entity in &catalog.entities {
        assert!(
            !entity.methods.is_empty(),
            "{} has no methods",
            entity.entity
        );
    }
}

#[test]
fn the_catalog_serializes_for_the_web_app() {
    let table = match load(&small()) {
        Ok(table) => table,
        Err(error) => panic!("the small table doesn't load: {error}"),
    };
    assert_eq!(
        serde_json::to_value(table.catalog()).unwrap_or_default(),
        json!({
            "kinds": ["read", "write", "send", "delete"],
            "entities": [{
                "entity": "tasks",
                "label": "Tasks",
                "description": "Tasks.",
                "methods": [
                    { "method": "Task.rename", "kind": "write", "summary": "" },
                    { "method": "tasks.create", "kind": "write", "summary": "Create a task." }
                ]
            }]
        })
    );
}

#[test]
fn the_loader_refuses_a_broken_table() {
    let mut unknown_receiver = small();
    unknown_receiver["receivers"]["tasks"]["members"]["byId"]["call"]["returns"] =
        json!({ "object": ["Ghost"] });
    assert_eq!(
        load(&unknown_receiver),
        Err(KindTableError::UnknownReceiver {
            at: "tasks.byId".to_owned(),
            receiver: "Ghost".to_owned()
        })
    );

    let mut unknown_shape = small();
    unknown_shape["types"]["Hit"] = json!({ "list": { "shape": "Missing" } });
    assert_eq!(
        load(&unknown_shape),
        Err(KindTableError::UnknownShape {
            at: "types.Hit".to_owned(),
            shape: "Missing".to_owned()
        })
    );

    let mut no_hint = small();
    no_hint["receivers"]["tasks"]["members"]["create"]["call"]
        .as_object_mut()
        .map(|call| call.remove("hint"));
    assert_eq!(
        load(&no_hint),
        Err(KindTableError::MissingHint {
            key: "tasks.create".to_owned()
        })
    );

    let mut thenable = small();
    thenable["receivers"]["Task"]["members"]["then"] =
        json!({ "call": { "returns": "data", "request": false } });
    assert_eq!(
        load(&thenable),
        Err(KindTableError::ReservedName {
            key: "Task.then".to_owned()
        })
    );

    let mut image = small();
    image["receivers"]["Task"]["members"]
        .as_object_mut()
        .map(|members| members.remove("toJSON"));
    assert_eq!(
        load(&image),
        Err(KindTableError::ImageWithoutToJson {
            receiver: "Task".to_owned()
        })
    );

    let mut unlisted = small();
    unlisted["entities"] = json!([]);
    assert_eq!(
        load(&unlisted),
        Err(KindTableError::UnknownEntity {
            key: "Task.rename".to_owned(),
            entity: "tasks".to_owned()
        })
    );

    assert!(matches!(
        KindTable::from_json("{}"),
        Err(KindTableError::Format(_))
    ));
}

#[test]
fn kinds_use_the_grammar_spelling() {
    let kind: Result<Kind, _> = serde_json::from_value(json!({
        "oneOf": [
            { "record": { "task": { "object": ["Task"] } } },
            { "stream": { "tuple": ["data", "opaque"] } }
        ]
    }));
    assert_eq!(
        kind.ok(),
        Some(Kind::OneOf(vec![
            Kind::Record(BTreeMap::from([(
                "task".to_owned(),
                Kind::Object(vec!["Task".to_owned()])
            )])),
            Kind::Stream(Box::new(Kind::Tuple(vec![Kind::Data, Kind::Opaque]))),
        ]))
    );
    assert_eq!(
        serde_json::to_value(Member::Hidden).ok(),
        Some(json!("hidden"))
    );
}
