use pretty_assertions::assert_eq;
use serde_json::json;

use super::*;

#[cfg(feature = "embedded")]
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

#[cfg(feature = "embedded")]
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

#[cfg(feature = "embedded")]
#[test]
fn the_embedded_table_round_trips_through_json() {
    let data = table().data();
    let text = serde_json::to_string(data).unwrap_or_default();
    assert_eq!(
        load(&serde_json::from_str(&text).unwrap_or_default()).map(|t| t.data().clone()),
        Ok(data.clone())
    );
}

#[cfg(feature = "embedded")]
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

#[cfg(feature = "embedded")]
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

#[cfg(feature = "embedded")]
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

#[cfg(feature = "embedded")]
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

#[cfg(feature = "embedded")]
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

#[cfg(feature = "embedded")]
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

#[test]
fn the_loader_refuses_what_the_grammar_rules_out() {
    let mut version = small();
    version["version"] = json!(2);
    assert_eq!(load(&version), Err(KindTableError::Version(2)));

    let mut context = small();
    context["context"]["token"] = json!("data");
    assert_eq!(
        load(&context),
        Err(KindTableError::UnknownContext {
            name: "token".to_owned()
        })
    );

    let mut empty = small();
    empty["receivers"]["tasks"]["members"]["byId"]["call"]["returns"] = json!({ "object": [] });
    assert_eq!(
        load(&empty),
        Err(KindTableError::EmptyReceivers {
            at: "tasks.byId".to_owned()
        })
    );

    let mut recursive = small();
    recursive["types"]["Loop"] = json!({ "record": { "next": { "list": { "shape": "Other" } } } });
    recursive["types"]["Other"] = json!({ "record": { "back": { "shape": "Loop" } } });
    assert!(matches!(
        load(&recursive),
        Err(KindTableError::RecursiveShape { .. })
    ));

    // A misspelled flag must not silently default `request` to false.
    let mut typo = small();
    typo["receivers"]["tasks"]["members"]["byId"]["call"]["requst"] = json!(true);
    assert!(matches!(load(&typo), Err(KindTableError::Format(_))));
    let mut extra = small();
    extra["receivers"]["Task"]["owner"] = json!("x");
    assert!(matches!(load(&extra), Err(KindTableError::Format(_))));

    let mut free_promise = small();
    free_promise["receivers"]["tasks"]["members"]["byId"]["call"]["returns"] =
        json!({ "promise": { "object": ["Task"] } });
    assert_eq!(
        load(&free_promise),
        Err(KindTableError::FreeRequest {
            key: "tasks.byId".to_owned()
        })
    );
    let mut free_stream = small();
    free_stream["receivers"]["Task"]["members"]["id"]["prop"]["kind"] = json!({ "stream": "data" });
    assert_eq!(
        load(&free_stream),
        Err(KindTableError::FreeRequest {
            key: "Task.id".to_owned()
        })
    );

    for name in [
        "toJSON",
        "valueOf",
        "hasOwnProperty",
        "constructor",
        "__proto__",
    ] {
        let mut reserved = small();
        reserved["receivers"]["Task"]["members"][name] =
            json!({ "call": { "returns": "data", "request": false } });
        assert!(
            matches!(load(&reserved), Err(KindTableError::ReservedName { .. })),
            "{name}"
        );
    }
}

#[test]
fn one_of_is_joined_field_by_field_or_read_as_opaque() {
    let mut joined = small();
    joined["receivers"]["tasks"]["members"]["all"] = json!({ "call": {
        "returns": { "stream": { "oneOf": [
            { "record": { "entity": { "object": ["Task"] } } },
            { "record": { "entity": { "object": ["tasks"] }, "channel": { "object": ["macro"] } } }
        ] } },
        "request": true, "hint": "read"
    } });
    joined["receivers"]["tasks"]["members"]["mixed"] = json!({ "call": {
        "returns": { "oneOf": ["data", { "object": ["Task"] }] },
        "request": false
    } });
    joined["receivers"]["tasks"]["members"]["lists"] = json!({ "call": {
        "returns": { "oneOf": [{ "list": { "object": ["Task"] } }, { "list": { "object": ["tasks"] } }] },
        "request": false
    } });
    let table = load(&joined).unwrap();

    assert_eq!(
        table.warnings(),
        [KindTableWarning {
            at: "tasks.mixed".to_owned(),
            message: "a `oneOf` whose variants have no join at 1 position(s), read as opaque there"
                .to_owned()
        }]
    );

    let Lookup::Call(all) = table.lookup("tasks", "all") else {
        panic!("tasks.all is a call");
    };
    let Kind::Stream(hit) = &all.returns else {
        panic!("tasks.all is a stream");
    };
    let Kind::OneOf(variants) = hit.as_ref() else {
        panic!("the table keeps the variants");
    };
    assert_eq!(
        table.join_one_of(variants),
        Kind::Record(BTreeMap::from([
            ("channel".to_owned(), Kind::Object(vec!["macro".to_owned()])),
            (
                "entity".to_owned(),
                Kind::Object(vec!["Task".to_owned(), "tasks".to_owned()])
            ),
        ]))
    );

    let Lookup::Call(lists) = table.lookup("tasks", "lists") else {
        panic!("tasks.lists is a call");
    };
    let Kind::OneOf(variants) = &lists.returns else {
        panic!("tasks.lists is a oneOf");
    };
    assert_eq!(
        table.join_one_of(variants),
        Kind::List(Box::new(Kind::Object(vec![
            "Task".to_owned(),
            "tasks".to_owned()
        ])))
    );

    // Data and a record of data join; a data variant and an object do not,
    // and only the position where they meet is opaque.
    assert_eq!(
        table.join_one_of(&[Kind::Data, Kind::Record(BTreeMap::new())]),
        Kind::Data
    );
    assert_eq!(
        table.join_one_of(&[Kind::Data, Kind::Object(vec!["Task".to_owned()])]),
        Kind::Opaque
    );
    let knob = |value: Kind| {
        Kind::Record(BTreeMap::from([
            ("value".to_owned(), value),
            ("owner".to_owned(), Kind::Object(vec!["Task".to_owned()])),
        ]))
    };
    assert_eq!(
        table.join_one_of(&[
            knob(Kind::Data),
            knob(Kind::Object(vec!["tasks".to_owned()]))
        ]),
        knob(Kind::Opaque)
    );
}

#[cfg(feature = "embedded")]
#[test]
fn the_embedded_table_joins_the_shapes_programs_build() {
    // A union whose variants hold data in one place and a handle in the
    // other (a knob's `value`) is opaque at that place only; the shapes a
    // program builds and passes to the SDK join everywhere else.
    let warned: Vec<&str> = table().warnings().iter().map(|w| w.at.as_str()).collect();
    for shape in [
        "types.RoutineOptions",
        "types.RoutineTriggerOptions",
        "types.RoutineStepOptions",
        "types.EntityReference",
        "search.all",
    ] {
        assert!(
            !warned.contains(&shape),
            "{shape} has a conflict: {warned:?}"
        );
    }
}
