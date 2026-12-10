//! Property tests over generated tables and programs that walk them.
//!
//! A program is built from a generated table by walking from `macro`: each
//! step picks a value held so far and one of its receiver's members, reads or
//! calls it, and keeps the result. Many are accepted; the properties below
//! are about accepted programs and the report.

#[path = "support/table_strategy.rs"]
mod table_strategy;

use agent_language::{KindTable, Lookup, analyze};
use proptest::prelude::*;
use serde_json::{Value, json};
use table_strategy::{GeneratedTable, generated_table};

/// A table and a program that walks it, built from random choices.
#[derive(Clone, Debug)]
struct Walk {
    table: GeneratedTable,
    src: String,
}

/// The receivers an `object` kind names, if the kind is one (or a promise of one).
fn object_receivers(kind: &Value) -> Option<Vec<String>> {
    let kind = kind.get("promise").unwrap_or(kind);
    let names = kind.get("object")?.as_array()?;
    Some(
        names
            .iter()
            .filter_map(|name| name.as_str().map(str::to_string))
            .collect(),
    )
}

/// Builds the program for a table from a list of choices.
fn walk_program(table: &Value, choices: &[(usize, usize)]) -> String {
    // Each held value: its variable name and its receivers.
    let mut held: Vec<(String, Vec<String>)> =
        vec![("macro".to_string(), vec!["macro".to_string()])];
    let mut lines: Vec<String> = Vec::new();

    for (step, (pick_value, pick_member)) in choices.iter().enumerate() {
        let Some((name, receivers)) = held.get(pick_value % held.len()).cloned() else {
            continue;
        };
        let Some(receiver) = receivers.first() else {
            continue;
        };
        let Some(members) = table["receivers"][receiver]["members"].as_object() else {
            continue;
        };
        let usable: Vec<(&String, &Value)> = members
            .iter()
            .filter(|(_, member)| member.is_object())
            .collect();
        if usable.is_empty() {
            continue;
        }
        let (member, entry) = usable[pick_member % usable.len()];
        let variable = format!("v{step}");

        if let Some(prop) = entry.get("prop") {
            lines.push(format!("  const {variable} = {name}.{member};"));
            if let Some(next) = object_receivers(&prop["kind"])
                && prop["kind"].get("promise").is_none()
            {
                held.push((variable, next));
            }
        } else if let Some(call) = entry.get("call") {
            let returns = &call["returns"];
            if returns.get("promise").is_some() {
                lines.push(format!("  const {variable} = await {name}.{member}();"));
            } else {
                lines.push(format!("  const {variable} = {name}.{member}();"));
            }
            if let Some(next) = object_receivers(returns) {
                held.push((variable, next));
            }
        }
    }

    format!(
        "export async function main({{ macro }}: CodeContext) {{\n{}\n  return {{ data: null }};\n}}\n",
        lines.join("\n")
    )
}

fn walk() -> impl Strategy<Value = Walk> {
    (
        generated_table(),
        proptest::collection::vec((0usize..8, 0usize..16), 1..8),
    )
        .prop_map(|(table, choices)| {
            let src = walk_program(&table.json, &choices);
            Walk { table, src }
        })
}

fn load(json: &Value) -> KindTable {
    KindTable::from_json(&json.to_string()).unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn analysis_is_deterministic(walk in walk()) {
        let table = KindTable::from_json(&walk.table.text()).unwrap();
        let first = analyze(&walk.src, &table);
        let second = analyze(&walk.src, &load(&walk.table.json));
        prop_assert_eq!(first, second);
    }

    #[test]
    fn every_reported_key_is_a_table_member(walk in walk()) {
        let table = load(&walk.table.json);
        let Ok(analysis) = analyze(&walk.src, &table) else {
            return Ok(());
        };

        for site in &analysis.calls {
            let request = match table.lookup(&site.receiver, &site.member) {
                Lookup::Call(call) => call.request,
                Lookup::Prop(prop) => prop.request,
                other => return Err(TestCaseError::fail(format!("{} is {other:?}", site.key))),
            };
            prop_assert_eq!(request, analysis.methods.contains(&site.key), "{}", site.key);
            prop_assert_eq!(!request, analysis.free.contains(&site.key), "{}", site.key);
        }
    }

    /// Making a free member request-making never loses a key: the program
    /// stays accepted and the member's keys move from free to requests.
    #[test]
    fn a_free_member_turned_request_making_is_still_reported(walk in walk(), pick in 0usize..64) {
        let table = load(&walk.table.json);
        let Ok(before) = analyze(&walk.src, &table) else {
            return Ok(());
        };
        let Some(key) = before.free.iter().nth(pick % before.free.len().max(1)).cloned() else {
            return Ok(());
        };
        let site = before.calls.iter().find(|site| site.key == key).unwrap();

        let mut json = walk.table.json.clone();
        let entry = &mut json["receivers"][&site.receiver]["members"][&site.member];
        let form = if entry.get("call").is_some() { "call" } else { "prop" };
        entry[form]["request"] = json!(true);
        entry[form]["hint"] = json!("read");

        let after = analyze(&walk.src, &load(&json));
        prop_assert!(after.is_ok(), "{:?}", after.err());
        let after = after.unwrap();
        prop_assert!(after.methods.contains(&key));
        prop_assert!(!after.free.contains(&key));
        prop_assert!(before.methods.is_subset(&after.methods));
    }

    #[test]
    fn unused_receivers_change_nothing(walk in walk()) {
        let mut json = walk.table.json.clone();
        json["receivers"]["Unused"] = json!({
            "entity": "things",
            "members": {
                "go": { "call": { "returns": { "object": ["Unused"] }, "request": true, "hint": "delete" } },
                "toJSON": "hidden"
            }
        });
        json["types"]["Unused"] = json!({ "object": ["Unused"] });

        let before = analyze(&walk.src, &load(&walk.table.json));
        let after = analyze(&walk.src, &load(&json));
        prop_assert_eq!(before, after);
    }
}

#[test]
fn walks_are_often_accepted() {
    // The walk is only useful if it yields accepted programs; check one by hand.
    let table = json!({
        "version": 1,
        "sdk": "walk",
        "context": { "macro": { "object": ["macro"] } },
        "receivers": {
            "macro": { "entity": "things", "members": { "c0": { "prop": { "kind": { "object": ["C0"] } } } } },
            "C0": { "entity": "things", "members": { "make": { "call": { "returns": { "promise": { "object": ["C0"] } }, "request": true, "hint": "write" } } } }
        },
        "types": {},
        "images": [],
        "errorFields": [],
        "entities": [{ "entity": "things", "label": "Things", "description": "Things." }]
    });
    let src = walk_program(&table, &[(0, 0), (1, 0), (2, 0)]);
    let analysis = analyze(&src, &load(&table)).unwrap();
    assert_eq!(
        analysis.methods.into_iter().collect::<Vec<_>>(),
        vec!["C0.make".to_string()]
    );
}

#[test]
fn a_fair_share_of_generated_walks_is_accepted() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;

    let mut runner = TestRunner::deterministic();
    let strategy = walk();
    let mut accepted = 0;
    let mut with_keys = 0;
    let total = 300;

    for _ in 0..total {
        let walk = strategy.new_tree(&mut runner).unwrap().current();
        if let Ok(analysis) = analyze(&walk.src, &load(&walk.table.json)) {
            accepted += 1;
            if !analysis.calls.is_empty() {
                with_keys += 1;
            }
        }
    }

    // The properties above are about accepted programs; make sure there are many.
    assert!(
        accepted * 3 > total,
        "only {accepted} of {total} walks accepted"
    );
    assert!(
        with_keys * 5 > total,
        "only {with_keys} of {total} walks report a key"
    );
}
