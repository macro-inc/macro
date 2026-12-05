//! A team admin's edit of what the agent is called or does, committed to the
//! files its invite seeded: the name in `agent.json`, the job description in
//! `config/persona.json`. Each edit changes one key and keeps every other,
//! since the agent writes to both files too.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Message of the commit a rename makes.
pub(crate) const RENAME_COMMIT_MESSAGE: &str = "Rename the agent";

/// Message of the commit a job description change makes.
pub(crate) const JOB_COMMIT_MESSAGE: &str = "Change the agent's job description";

/// What changes; at least one field is set.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileChange {
    /// The agent's new display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What the agent is now responsible for; may be empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job_description: Option<String>,
}

/// A file the edit could not read as a JSON object.
#[derive(Debug, thiserror::Error)]
pub enum ProfileFileError {
    /// `agent.json` is missing; a repo without it has no agent to rename.
    #[error("the repo has no agent.json")]
    MissingSettings,
    /// `agent.json` is not a JSON object.
    #[error("agent.json is not a JSON object")]
    InvalidSettings,
    /// The edited file could not be written as JSON.
    #[error("the edited file could not be written: {0}")]
    Write(#[from] serde_json::Error),
}

fn pretty(object: &Map<String, Value>) -> Result<Vec<u8>, ProfileFileError> {
    Ok(format!("{}\n", serde_json::to_string_pretty(object)?).into_bytes())
}

/// `agent.json` with its `name` replaced.
pub(crate) fn renamed_settings(
    settings: Option<&[u8]>,
    name: &str,
) -> Result<Vec<u8>, ProfileFileError> {
    let settings = settings.ok_or(ProfileFileError::MissingSettings)?;
    let Ok(Value::Object(mut object)) = serde_json::from_slice(settings) else {
        return Err(ProfileFileError::InvalidSettings);
    };
    object.insert("name".into(), name.into());
    pretty(&object)
}

/// `config/persona.json` with its `jobDescription` replaced. A missing file
/// (an invite that only named the agent) starts with an empty personality,
/// as the teammate's reader requires one; a file that isn't a JSON object
/// is unreadable to the teammate too, so it starts afresh.
pub(crate) fn persona_with_job(
    persona: Option<&[u8]>,
    job_description: &str,
) -> Result<Vec<u8>, ProfileFileError> {
    let mut object = match persona.map(serde_json::from_slice::<Value>) {
        Some(Ok(Value::Object(object))) => object,
        _ => Map::new(),
    };
    object.insert("jobDescription".into(), job_description.into());
    object
        .entry("personality")
        .or_insert_with(|| Value::String(String::new()));
    pretty(&object)
}
