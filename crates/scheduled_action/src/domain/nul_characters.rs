//! A routine can't hold the NUL character (U+0000): PostgreSQL text and
//! `jsonb` refuse it, so saving one would fail in the database. Saving and
//! checking refuse it first and say where it is, so its author can fix it.
//! Nothing is stripped: a NUL in code means something there, and removing it
//! would save code other than what was checked.
//!
//! A place is named by structure (step numbers, valid knob names, keys
//! shaped like field names), never by a step's title or a key that may be
//! its author's text. It is told to the caller alone
//! (`ActionPolicyError::for_caller`); the error's own text, which spans
//! record, names no place.

use routine_program::KnobName;
use serde_json::Value;

use super::models::{ActionConfiguration, ActionPolicyError};

#[cfg(test)]
mod test;

/// Refuse `input` when any part of it saving stores holds a NUL character,
/// naming the first such place.
pub(crate) fn refuse_nul(input: &ActionConfiguration) -> Result<(), ActionPolicyError> {
    match nul_place(input) {
        Some(place) => Err(ActionPolicyError::NulCharacter(place)),
        None => Ok(()),
    }
}

/// Refuse a sub-routine key that holds a NUL character.
pub(crate) fn refuse_nul_in_key(key: &str) -> Result<(), ActionPolicyError> {
    if key.contains('\0') {
        return Err(ActionPolicyError::NulCharacter("the key".to_owned()));
    }
    Ok(())
}

/// Where `input` holds a NUL character, for its author, e.g. `the code of
/// step 2`.
fn nul_place(input: &ActionConfiguration) -> Option<String> {
    if input.name.contains('\0') {
        return Some("the name".to_owned());
    }
    if input.description.contains('\0') {
        return Some("the description".to_owned());
    }
    if let Some(place) = task_place(&input.task) {
        return Some(place);
    }
    // Serialized as saving stores them; a value that won't serialize is
    // refused by saving's other checks.
    // Its filters are sorted when read, so an index wouldn't be the
    // author's: the path names the field alone.
    if let Ok(trigger) = serde_json::to_value(&input.trigger)
        && let Some(path) = nul_path(&trigger)
    {
        return Some(format!("the trigger, at `{}`", render_field(&path)));
    }
    if let Some(appearance) = &input.appearance
        && let Ok(appearance) = serde_json::to_value(appearance)
        && nul_path(&appearance).is_some()
    {
        return Some("the appearance".to_owned());
    }
    None
}

/// Where `task` holds a NUL, as [`refuse_nul`] names it.
pub(crate) fn nul_in_task(task: &Value) -> Option<String> {
    task_place(task)
}

/// Whether any string or key in `value` holds a NUL.
pub(crate) fn holds_nul(value: &Value) -> bool {
    nul_path(value).is_some()
}

/// A NUL in a task, named by its step when it is in one.
fn task_place(task: &Value) -> Option<String> {
    let path = nul_path(task)?;
    let step = match (path.first(), path.get(1)) {
        (Some(Segment::Key(key)), Some(Segment::Index(index))) if key == "steps" => task
            .get("steps")
            .and_then(|steps| steps.get(index))
            .map(|step| (index, step)),
        _ => None,
    };
    let Some((index, step)) = step else {
        return Some(format!("the task, at `{}`", render(&path)));
    };
    let number = index + 1;
    let label = match step.get("type").and_then(Value::as_str) {
        Some("agent") => format!("step {number} (Ask AI)"),
        _ => format!("step {number}"),
    };
    let field = path.get(2..).unwrap_or_default();
    Some(match field {
        [Segment::Key(key)] => match key.as_str() {
            "source" => format!("the code of {label}"),
            "title" | "summary" | "sentence" | "instructions" | "model" => {
                format!("the {key} of {label}")
            }
            _ => format!("{label}, at `{}`", render(field)),
        },
        [Segment::Key(knobs), Segment::Index(knob), ..] if knobs == "knobs" => {
            match step
                .get("knobs")
                .and_then(|knobs| knobs.get(knob))
                .and_then(|knob| knob.get("name"))
                .and_then(Value::as_str)
                .and_then(|name| KnobName::try_from(name.to_owned()).ok())
            {
                Some(name) => format!("knob `{name}` of {label}"),
                None => format!("a knob of {label}, at `{}`", render(field)),
            }
        }
        _ => format!("{label}, at `{}`", render(field)),
    })
}

/// One step into a JSON value.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Segment {
    Key(String),
    Index(usize),
}

/// The path to the first string or key in `value` that holds a NUL.
fn nul_path(value: &Value) -> Option<Vec<Segment>> {
    match value {
        Value::String(text) => text.contains('\0').then(Vec::new),
        Value::Array(items) => items.iter().enumerate().find_map(|(index, item)| {
            let mut path = nul_path(item)?;
            path.insert(0, Segment::Index(index));
            Some(path)
        }),
        Value::Object(fields) => fields.iter().find_map(|(key, field)| {
            if key.contains('\0') {
                return Some(vec![Segment::Key(key.clone())]);
            }
            let mut path = nul_path(field)?;
            path.insert(0, Segment::Key(key.clone()));
            Some(path)
        }),
        Value::Null | Value::Bool(_) | Value::Number(_) => None,
    }
}

/// `path` as `knobs[0].value`, a key that isn't shaped like a field's name
/// as `*`.
fn render(path: &[Segment]) -> String {
    render_with(path, |index| format!("[{index}]"))
}

/// `path` as `filters[].condition`: the field, at whichever index.
fn render_field(path: &[Segment]) -> String {
    render_with(path, |_| "[]".to_owned())
}

fn render_with(path: &[Segment], index: impl Fn(usize) -> String) -> String {
    let mut rendered = String::new();
    for segment in path {
        match segment {
            Segment::Key(key) => {
                if !rendered.is_empty() {
                    rendered.push('.');
                }
                rendered.push_str(field_name(key).unwrap_or("*"));
            }
            Segment::Index(at) => rendered.push_str(&index(*at)),
        }
    }
    rendered
}

/// `key` when it is shaped like a field's name (`user_prompt`, `slug`): an
/// ASCII letter or `_`, then up to 31 more or digits. Anything else may be
/// its author's text, and holds a NUL when the NUL is in the key.
fn field_name(key: &str) -> Option<&str> {
    let mut chars = key.chars();
    let valid = key.len() <= 32
        && chars
            .next()
            .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then_some(key)
}
