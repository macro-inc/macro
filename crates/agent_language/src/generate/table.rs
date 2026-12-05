//! Random kind tables (section 5.1) driven by an `Unstructured`, for fuzzing
//! the analyzer. Same shape as the proptest strategy in
//! `tests/support/table_strategy.rs`: receivers `macro`, `AgentSession`,
//! `CodeExecution` and up to five classes `C0…C4`; shapes `S0…S2` refer only
//! to lower-numbered shapes, so none recurse.

use arbitrary::Unstructured;
use serde_json::{Map, Value, json};

/// Member names a receiver draws from: ordinary names, names shared with
/// built-in data methods, and names the analyzer treats specially.
const MEMBER_NAMES: [&str; 14] = [
    "id", "name", "rename", "create", "items", "delete", "join", "search", "at", "values", "owner",
    "list", "byId", "send",
];

/// Names a receiver may have only as hidden members.
const HIDDEN_ONLY: [&str; 4] = ["then", "toString", "client", "_client"];

const HINTS: [&str; 4] = ["read", "write", "send", "delete"];

const SHAPES: usize = 3;

fn byte(u: &mut Unstructured<'_>) -> u8 {
    u.arbitrary::<u8>().unwrap_or(0)
}

fn pick(u: &mut Unstructured<'_>, n: usize) -> usize {
    if n <= 1 {
        return 0;
    }

    usize::from(byte(u)) % n
}

fn hint(u: &mut Unstructured<'_>) -> &'static str {
    HINTS.get(pick(u, HINTS.len())).copied().unwrap_or("read")
}

/// A kind over `receivers`, possibly naming shapes below `shape_limit`.
fn kind(u: &mut Unstructured<'_>, receivers: &[String], shape_limit: usize, depth: u8) -> Value {
    let container = depth < 3 && byte(u) >= 160;

    if container {
        let inner = |u: &mut Unstructured<'_>| kind(u, receivers, shape_limit, depth + 1);

        return match pick(u, 6) {
            0 => json!({ "list": inner(u) }),
            1 => {
                let count = 1 + pick(u, 2);
                let kinds: Vec<Value> = (0..count).map(|_| inner(u)).collect();
                json!({ "tuple": kinds })
            }
            2 => {
                let mut fields = Map::new();
                let count = 1 + pick(u, 2);

                for _ in 0..count {
                    let field = ["a", "b", "c"].get(pick(u, 3)).copied().unwrap_or("a");
                    fields.insert(field.to_string(), inner(u));
                }

                json!({ "record": fields })
            }
            3 => json!({ "promise": inner(u) }),
            4 => json!({ "stream": inner(u) }),
            _ => json!({ "oneOf": [inner(u), inner(u)] }),
        };
    }

    match pick(u, 6) {
        2 => json!("opaque"),
        3 | 4 => {
            let mut names: Vec<&String> = receivers
                .iter()
                .filter(|_| byte(u) >= 200)
                .take(2)
                .collect();

            if names.is_empty()
                && let Some(name) = receivers.get(pick(u, receivers.len()))
            {
                names.push(name);
            }

            json!({ "object": names })
        }
        5 if shape_limit > 0 => json!({ "shape": format!("S{}", pick(u, shape_limit)) }),
        _ => json!("data"),
    }
}

/// A promise or a stream is only ever returned by a request-making member
/// (the loader refuses one marked free).
fn starts_a_request(kind: &Value) -> bool {
    kind.get("promise").is_some() || kind.get("stream").is_some()
}

fn member(u: &mut Unstructured<'_>, receivers: &[String]) -> Value {
    let request = byte(u) >= 128;

    match pick(u, 8) {
        0 => json!("hidden"),
        1..=3 => {
            let kind = kind(u, receivers, SHAPES, 0);

            if request || starts_a_request(&kind) {
                json!({ "prop": { "kind": kind, "request": true, "hint": hint(u) } })
            } else {
                json!({ "prop": { "kind": kind } })
            }
        }
        _ => {
            let returns = kind(u, receivers, SHAPES, 0);

            if request || starts_a_request(&returns) {
                json!({ "call": { "returns": returns, "request": true, "hint": hint(u) } })
            } else {
                json!({ "call": { "returns": returns, "request": false } })
            }
        }
    }
}

fn receiver(u: &mut Unstructured<'_>, receivers: &[String]) -> Value {
    let mut members = Map::new();
    let count = 1 + pick(u, 5);

    for _ in 0..count {
        let name = MEMBER_NAMES
            .get(pick(u, MEMBER_NAMES.len()))
            .copied()
            .unwrap_or("id");
        let entry = member(u, receivers);
        members.insert(name.to_string(), entry);
    }

    for name in HIDDEN_ONLY {
        if byte(u) >= 200 {
            members.insert(name.to_string(), json!("hidden"));
        }
    }

    // Every receiver may be returned as an image (K-RESULT needs a hidden toJSON).
    members.insert("toJSON".to_string(), json!("hidden"));
    json!({ "entity": "things", "members": members })
}

/// A random kind table as JSON text (section 5.1). The loader accepts it.
pub fn table(u: &mut Unstructured<'_>) -> String {
    let class_count = pick(u, 6);
    let mut receivers = vec![
        "macro".to_string(),
        "AgentSession".to_string(),
        "CodeExecution".to_string(),
    ];
    receivers.extend((0..class_count).map(|index| format!("C{index}")));

    let mut receiver_map = Map::new();

    for name in &receivers {
        let entry = receiver(u, &receivers);
        receiver_map.insert(name.clone(), entry);
    }

    let mut types = Map::new();

    for index in 0..SHAPES {
        let mut fields = Map::new();
        let count = 1 + pick(u, 2);

        for _ in 0..count {
            let field = ["a", "b", "c"].get(pick(u, 3)).copied().unwrap_or("a");
            fields.insert(field.to_string(), kind(u, &receivers, index, 0));
        }

        types.insert(format!("S{index}"), json!({ "record": fields }));
    }

    types.insert("Macro".to_string(), json!({ "object": ["macro"] }));

    for name in receivers.iter().skip(1) {
        types.insert(name.clone(), json!({ "object": [name] }));
    }

    let images: Vec<&String> = receivers
        .iter()
        .filter(|_| byte(u) >= 220)
        .take(2)
        .collect();

    json!({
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
    })
    .to_string()
}
