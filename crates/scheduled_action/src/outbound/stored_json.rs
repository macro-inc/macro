//! JSON as PostgreSQL `jsonb` accepts it.

use serde_json::Value;

#[cfg(test)]
mod test;

/// `value` without NUL characters (U+0000) in its strings and keys:
/// PostgreSQL refuses `\u0000` in `jsonb`. For what a run recorded, such as
/// a code step's output or an error quoting it, where losing the character
/// is better than losing the record.
pub(crate) fn without_nul(mut value: Value) -> Value {
    strip(&mut value);
    value
}

fn strip(value: &mut Value) {
    match value {
        Value::String(text) => {
            if text.contains('\0') {
                text.retain(|character| character != '\0');
            }
        }
        Value::Array(items) => items.iter_mut().for_each(strip),
        Value::Object(fields) => {
            if fields.keys().any(|key| key.contains('\0')) {
                *fields = std::mem::take(fields)
                    .into_iter()
                    .map(|(key, field)| (key.replace('\0', ""), field))
                    .collect();
            }
            fields.values_mut().for_each(strip);
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}
