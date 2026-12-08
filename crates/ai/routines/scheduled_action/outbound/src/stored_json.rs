//! JSON as PostgreSQL `jsonb` accepts it.

use serde_json::{Map, Value};

#[cfg(test)]
mod test;

/// What stands for a NUL the store can't hold: the replacement character,
/// so a reader sees that one was there.
const REPLACEMENT: &str = "\u{FFFD}";

/// `value` with each NUL character (U+0000) in its strings and keys
/// replaced: PostgreSQL refuses `\u0000` in `jsonb`. For what a run
/// recorded, such as a code step's output or an error quoting it, where
/// losing the character is better than losing the record.
pub(crate) fn without_nul(mut value: Value) -> Value {
    replace_nul(&mut value);
    value
}

fn replace_nul(value: &mut Value) {
    match value {
        Value::String(text) => {
            if text.contains('\0') {
                *text = text.replace('\0', REPLACEMENT);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(replace_nul),
        Value::Object(fields) => {
            if fields.keys().any(|key| key.contains('\0')) {
                let (with_nul, plain): (Vec<_>, Vec<_>) = std::mem::take(fields)
                    .into_iter()
                    .partition(|(key, _)| key.contains('\0'));
                let mut replaced: Map<String, Value> = plain.into_iter().collect();
                for (key, field) in with_nul {
                    let key = unused_key(&replaced, key.replace('\0', REPLACEMENT));
                    replaced.insert(key, field);
                }
                *fields = replaced;
            }
            fields.values_mut().for_each(replace_nul);
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// `key`, or when `fields` already has it (a key the run wrote as it is, or
/// another whose NUL was replaced the same way), `key#2`, `key#3`…: no
/// value the run recorded is dropped.
fn unused_key(fields: &Map<String, Value>, key: String) -> String {
    if !fields.contains_key(&key) {
        return key;
    }
    // Of these `fields.len() + 1` names, at least one is free.
    for n in 2..=fields.len() + 2 {
        let candidate = format!("{key}#{n}");
        if !fields.contains_key(&candidate) {
            return candidate;
        }
    }
    key
}
