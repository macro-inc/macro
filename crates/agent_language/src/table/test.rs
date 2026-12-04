use super::*;

/// A minimal valid table; each test replaces one part of it.
fn table_with(receivers: &str, types: &str, images: &str) -> String {
    format!(
        r#"{{
  "version": 1,
  "sdk": "test",
  "context": {{ "macro": {{ "object": ["macro"] }} }},
  "receivers": {{
    "macro": {{ "members": {{
      "tasks": {{ "prop": {{ "kind": {{ "object": ["tasks"] }} }} }},
      "_client": "hidden"
    }} }},
    "tasks": {{ "members": {{
      "byId": {{ "call": {{ "returns": {{ "object": ["Task"] }}, "request": false }} }},
      "create": {{ "call": {{ "returns": {{ "promise": {{ "object": ["Task"] }} }}, "request": true, "hint": "write" }} }}
    }} }},
    "Task": {{ "class": "Task", "extends": "Document", "members": {{
      "id": {{ "prop": {{ "kind": "data" }} }},
      "rename": {{ "call": {{ "returns": {{ "promise": "data" }}, "request": true, "hint": "write", "declaredIn": "Document" }} }},
      "toJSON": "hidden"
    }} }}
    {receivers}
  }},
  "types": {{ "Task": {{ "object": ["Task"] }} {types} }},
  "images": [{images}],
  "errorFields": ["status"]
}}"#
    )
}

fn load(receivers: &str, types: &str, images: &str) -> Result<KindTable, KindTableError> {
    KindTable::from_json(&table_with(receivers, types, images))
}

#[test]
fn lookup_answers_call_prop_hidden_and_absent() {
    let table = load("", "", r#""Task""#).unwrap();

    let Lookup::Call(create) = table.lookup("tasks", "create") else {
        panic!("tasks.create is a call");
    };
    assert_eq!(create.returns, Kind::promise(Kind::obj(["Task"]).unwrap()));
    assert!(create.request);
    assert_eq!(create.hint, Some(Hint::Write));

    let Lookup::Call(rename) = table.lookup("Task", "rename") else {
        panic!("Task.rename is a call");
    };
    assert_eq!(rename.declared_in.as_deref(), Some("Document"));

    let Lookup::Prop(tasks) = table.lookup("macro", "tasks") else {
        panic!("macro.tasks is a prop");
    };
    assert_eq!(tasks.kind, Kind::obj(["tasks"]).unwrap());
    assert!(!tasks.request);

    assert_eq!(table.lookup("macro", "_client"), Lookup::Hidden);
    assert_eq!(table.lookup("Task", "setStatus"), Lookup::Absent);
    assert_eq!(table.lookup("Task", "toString"), Lookup::Absent);
    assert_eq!(table.lookup("Nothing", "id"), Lookup::Absent);
    assert!(table.is_image("Task"));
    assert_eq!(table.context("macro"), Kind::obj(["macro"]).as_ref());
    assert_eq!(table.type_kind("Task"), Kind::obj(["Task"]).as_ref());
}

#[test]
fn a_receiver_named_in_a_kind_needs_an_entry() {
    let error = load(
        r#", "User": { "members": { "manager": { "prop": { "kind": { "object": ["Manager"] } } } } }"#,
        "",
        "",
    )
    .unwrap_err();

    assert!(
        matches!(&error, KindTableError::UnknownReceiver { receiver, .. } if receiver == "Manager"),
        "{error}"
    );
}

#[test]
fn reserved_names_cannot_be_usable() {
    for name in [
        "then",
        "constructor",
        "__proto__",
        "toString",
        "hasOwnProperty",
        "valueOf",
        "toJSON",
    ] {
        let receiver = format!(
            r#", "Odd": {{ "members": {{ "{name}": {{ "call": {{ "returns": "data", "request": false }} }} }} }}"#
        );
        let error = load(&receiver, "", "").unwrap_err();
        assert!(
            matches!(error, KindTableError::ReservedName { .. }),
            "{name}: {error}"
        );

        // Hidden is fine.
        let hidden = format!(r#", "Odd": {{ "members": {{ "{name}": "hidden" }} }}"#);
        assert!(load(&hidden, "", "").is_ok(), "{name} hidden");
    }
}

#[test]
fn a_request_making_member_needs_a_hint() {
    let call =
        r#", "Odd": { "members": { "go": { "call": { "returns": "data", "request": true } } } }"#;
    assert!(matches!(
        load(call, "", "").unwrap_err(),
        KindTableError::MissingHint { .. }
    ));

    let getter = r#", "Odd": { "members": { "label": { "prop": { "kind": { "promise": "data" }, "request": true } } } }"#;
    assert!(matches!(
        load(getter, "", "").unwrap_err(),
        KindTableError::MissingHint { .. }
    ));
}

#[test]
fn images_need_a_hidden_to_json() {
    let error = load("", "", r#""tasks""#).unwrap_err();
    assert!(
        matches!(error, KindTableError::ImageWithoutToJson { .. }),
        "{error}"
    );

    let error = load("", "", r#""Nothing""#).unwrap_err();
    assert!(
        matches!(error, KindTableError::ImageWithoutToJson { .. }),
        "{error}"
    );
}

#[test]
fn shapes_must_exist_and_not_recurse() {
    let missing = r#", "Odd": { "members": { "find": { "call": { "returns": { "shape": "Hit" }, "request": false } } } }"#;
    assert!(matches!(
        load(missing, "", "").unwrap_err(),
        KindTableError::UnknownShape { .. }
    ));

    let recursive = r#", "Loop": { "record": { "next": { "shape": "Loop" } } }"#;
    assert!(matches!(
        load("", recursive, "").unwrap_err(),
        KindTableError::RecursiveShape { .. }
    ));

    let similar = r#", "SimilarTask": { "record": { "task": { "object": ["Task"] } } }"#;
    let table = load("", similar, "").unwrap();
    assert_eq!(
        table.type_kind("SimilarTask"),
        Some(&Kind::record(
            [("task".to_string(), Kind::obj(["Task"]).unwrap())]
                .into_iter()
                .collect()
        ))
    );
}

#[test]
fn one_of_is_joined_field_by_field_or_made_opaque() {
    let hits = r#", "search": { "members": {
      "all": { "call": { "returns": { "stream": { "oneOf": [
        { "record": { "entity": { "object": ["Task"] } } },
        { "record": { "entity": { "object": ["tasks"] }, "channel": { "object": ["macro"] } } }
      ] } }, "request": true, "hint": "read" } },
      "mixed": { "call": { "returns": { "oneOf": ["data", { "object": ["Task"] }] }, "request": false } },
      "lists": { "call": { "returns": { "oneOf": [{ "list": { "object": ["Task"] } }, { "list": { "object": ["tasks"] } }] }, "request": false } }
    } }"#;
    let table = load(hits, "", "").unwrap();

    let Lookup::Call(all) = table.lookup("search", "all") else {
        panic!("search.all is a call");
    };
    let expected = Kind::stream(Kind::record(
        [
            ("entity".to_string(), Kind::obj(["Task", "tasks"]).unwrap()),
            ("channel".to_string(), Kind::obj(["macro"]).unwrap()),
        ]
        .into_iter()
        .collect(),
    ));
    assert_eq!(all.returns, expected);

    let Lookup::Call(mixed) = table.lookup("search", "mixed") else {
        panic!("search.mixed is a call");
    };
    assert_eq!(mixed.returns, Kind::Opaque);
    assert_eq!(table.warnings().len(), 1);
    assert_eq!(table.warnings()[0].at, "receivers.search.members.mixed");

    // Fresh SDK results join element by element, unlike program values.
    let Lookup::Call(lists) = table.lookup("search", "lists") else {
        panic!("search.lists is a call");
    };
    assert_eq!(
        lists.returns,
        Kind::list(Kind::obj(["Task", "tasks"]).unwrap())
    );
}

#[test]
fn malformed_tables_are_refused() {
    // A misspelled flag must not silently default `request` to false.
    let typo =
        r#", "Odd": { "members": { "go": { "call": { "returns": "data", "requst": true } } } }"#;
    assert!(matches!(
        load(typo, "", "").unwrap_err(),
        KindTableError::Format(_)
    ));

    let bad_kind = r#", "Odd": { "members": { "go": { "prop": { "kind": "number" } } } }"#;
    assert!(matches!(
        load(bad_kind, "", "").unwrap_err(),
        KindTableError::Format(_)
    ));

    let empty = r#", "Odd": { "members": { "go": { "prop": { "kind": { "object": [] } } } } }"#;
    assert!(matches!(
        load(empty, "", "").unwrap_err(),
        KindTableError::EmptyReceivers { .. }
    ));

    let version = table_with("", "", "").replace(r#""version": 1"#, r#""version": 2"#);
    assert!(matches!(
        KindTable::from_json(&version).unwrap_err(),
        KindTableError::Version(2)
    ));

    let context =
        table_with("", "", "").replace(r#""context": {"#, r#""context": { "token": "data","#);
    assert!(matches!(
        KindTable::from_json(&context).unwrap_err(),
        KindTableError::UnknownContext { .. }
    ));
}
