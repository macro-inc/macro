//! A routine can't hold the NUL character (U+0000): PostgreSQL text and
//! `jsonb` refuse it, so saving one would fail in the database. Saving and
//! checking refuse it first and say where it is, so its author can fix it.
//! Nothing is stripped: a NUL in code means something there, and removing it
//! would save code other than what was checked.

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
/// step 2 "Send the follow-up"`.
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
    if let Ok(trigger) = serde_json::to_value(&input.trigger)
        && let Some(path) = nul_path(&trigger)
    {
        return Some(format!("the trigger, at `{}`", render(&path)));
    }
    if let Some(appearance) = &input.appearance
        && let Ok(appearance) = serde_json::to_value(appearance)
        && nul_path(&appearance).is_some()
    {
        return Some("the appearance".to_owned());
    }
    None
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
        _ => match step.get("title").and_then(Value::as_str).map(printable) {
            Some(title) if !title.trim().is_empty() => {
                format!("step {number} \"{}\"", title.trim())
            }
            _ => format!("step {number}"),
        },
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
                .map(printable)
            {
                Some(name) if !name.is_empty() => format!("knob `{name}` of {label}"),
                _ => format!("{label}, at `{}`", render(field)),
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

/// `path` as `knobs[0].value`, without the NUL it may name.
fn render(path: &[Segment]) -> String {
    let mut rendered = String::new();
    for segment in path {
        match segment {
            Segment::Key(key) => {
                if !rendered.is_empty() {
                    rendered.push('.');
                }
                rendered.push_str(&printable(key));
            }
            Segment::Index(index) => rendered.push_str(&format!("[{index}]")),
        }
    }
    rendered
}

/// `text` without NUL characters, so a message naming it can be stored.
fn printable(text: &str) -> String {
    text.replace('\0', "")
}
