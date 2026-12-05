//! A proptest strategy for random valid kind tables (the "generated table").
//!
//! Tables are produced as JSON in the format of section 5.1, so every
//! generated table also goes through the loader's checks. Receivers are
//! `macro`, `AgentSession`, `CodeExecution` and up to five classes `C0…C4`;
//! shapes `S0…S2` may refer only to lower-numbered shapes, so none recurse.

use proptest::prelude::*;
use serde_json::{Map, Value, json};

/// Member names a generated receiver draws from: ordinary names, names shared
/// with built-in data methods, and names the analyzer must treat specially.
const MEMBER_NAMES: [&str; 14] = [
    "id", "name", "rename", "create", "items", "delete", "join", "search", "at", "values", "owner",
    "list", "byId", "send",
];

/// Names a generated receiver may have only as hidden members.
const HIDDEN_ONLY: [&str; 4] = ["then", "toString", "client", "_client"];

const SHAPES: usize = 3;

/// A generated table in the JSON format of section 5.1.
#[derive(Clone, Debug)]
pub struct GeneratedTable {
    /// The table in the format of section 5.1.
    pub json: Value,
}

impl GeneratedTable {
    /// The JSON text.
    pub fn text(&self) -> String {
        self.json.to_string()
    }
}

fn hint() -> impl Strategy<Value = &'static str> {
    prop_oneof![Just("read"), Just("write"), Just("send"), Just("delete")]
}

/// A kind over the given receivers, possibly naming shapes below `shape_limit`.
fn kind(receivers: Vec<String>, shape_limit: usize) -> BoxedStrategy<Value> {
    let objects = proptest::sample::subsequence(receivers, 1..=2)
        .prop_map(|names| json!({ "object": names }));

    let mut leaves = vec![
        Just(json!("data")).boxed(),
        Just(json!("data")).boxed(),
        Just(json!("opaque")).boxed(),
        objects.clone().boxed(),
        objects.boxed(),
    ];

    if shape_limit > 0 {
        leaves.push(
            (0..shape_limit)
                .prop_map(|index| json!({ "shape": format!("S{index}") }))
                .boxed(),
        );
    }

    let leaf = proptest::strategy::Union::new(leaves);

    leaf.prop_recursive(3, 12, 3, |inner| {
        prop_oneof![
            inner.clone().prop_map(|kind| json!({ "list": kind })),
            proptest::collection::vec(inner.clone(), 1..3)
                .prop_map(|kinds| json!({ "tuple": kinds })),
            proptest::collection::btree_map("[a-c]", inner.clone(), 1..3)
                .prop_map(|fields| json!({ "record": fields })),
            inner.clone().prop_map(|kind| json!({ "promise": kind })),
            inner.clone().prop_map(|kind| json!({ "stream": kind })),
            proptest::collection::vec(inner, 2..3).prop_map(|kinds| json!({ "oneOf": kinds })),
        ]
    })
    .boxed()
}

/// A promise or a stream is only ever returned by a request-making member.
fn starts_a_request(kind: &Value) -> bool {
    kind.get("promise").is_some() || kind.get("stream").is_some()
}

fn member(receivers: Vec<String>) -> impl Strategy<Value = Value> {
    let prop = (kind(receivers.clone(), SHAPES), any::<bool>(), hint()).prop_map(
        |(kind, request, hint)| {
            if request || starts_a_request(&kind) {
                json!({ "prop": { "kind": kind, "request": true, "hint": hint } })
            } else {
                json!({ "prop": { "kind": kind } })
            }
        },
    );

    let call =
        (kind(receivers, SHAPES), any::<bool>(), hint()).prop_map(|(returns, request, hint)| {
            if request || starts_a_request(&returns) {
                json!({ "call": { "returns": returns, "request": true, "hint": hint } })
            } else {
                json!({ "call": { "returns": returns, "request": false } })
            }
        });

    prop_oneof![1 => Just(json!("hidden")), 3 => prop, 4 => call]
}

fn receiver(receivers: Vec<String>) -> impl Strategy<Value = Value> {
    let usable = proptest::collection::btree_map(
        proptest::sample::select(MEMBER_NAMES.to_vec()),
        member(receivers),
        1..6,
    );
    let hidden = proptest::sample::subsequence(HIDDEN_ONLY.to_vec(), 0..=2);

    (usable, hidden).prop_map(|(usable, hidden)| {
        let mut members: Map<String, Value> = usable
            .into_iter()
            .map(|(name, member)| (name.to_string(), member))
            .collect();

        for name in hidden {
            members.insert(name.to_string(), json!("hidden"));
        }

        // Every receiver may be returned as an image (K-RESULT needs a hidden toJSON).
        members.insert("toJSON".to_string(), json!("hidden"));
        json!({ "entity": "things", "members": members })
    })
}

/// A random valid table.
pub fn generated_table() -> impl Strategy<Value = GeneratedTable> {
    (0usize..=5)
        .prop_flat_map(|class_count| {
            let mut receivers = vec![
                "macro".to_string(),
                "AgentSession".to_string(),
                "CodeExecution".to_string(),
            ];
            receivers.extend((0..class_count).map(|index| format!("C{index}")));

            let entries = proptest::collection::vec(receiver(receivers.clone()), receivers.len());
            let shapes: Vec<BoxedStrategy<Value>> = (0..SHAPES)
                .map(|index| {
                    proptest::collection::btree_map("[a-c]", kind(receivers.clone(), index), 1..3)
                        .prop_map(|fields| json!({ "record": fields }))
                        .boxed()
                })
                .collect();
            let images = proptest::sample::subsequence(receivers.clone(), 0..=2);

            (Just(receivers), entries, shapes, images)
        })
        .prop_map(|(receivers, entries, shapes, images)| {
            let receiver_map: Map<String, Value> = receivers.iter().cloned().zip(entries).collect();

            let mut types: Map<String, Value> = shapes
                .into_iter()
                .enumerate()
                .map(|(index, shape)| (format!("S{index}"), shape))
                .collect();
            types.insert("Macro".to_string(), json!({ "object": ["macro"] }));
            for name in receivers.iter().skip(1) {
                types.insert(name.clone(), json!({ "object": [name] }));
            }

            let json = json!({
                "version": 1,
                "sdk": "generated",
                "context": {
                    "macro": { "object": ["macro"] },
                    "session": { "object": ["AgentSession"] },
                    "execution": { "object": ["CodeExecution"] },
                },
                "receivers": receiver_map,
                "types": types,
                "images": images,
                "errorFields": ["status", "data"],
                "entities": [{ "entity": "things", "label": "Things", "description": "Things." }],
            });

            GeneratedTable { json }
        })
}
