//! The workspace every new repo starts from.

use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};

use crate::domain::voice::{VOICE_PATH, VoiceConfig, VoiceModel};

/// One file of the template.
#[derive(Debug, Clone, Copy)]
pub struct TemplateFile {
    /// Path inside the repo.
    pub path: &'static str,
    /// File contents.
    pub contents: &'static str,
    /// Whether git records it as executable (`bin/agent`).
    pub executable: bool,
}

/// The files of a new repo's initial commit.
#[derive(Debug, Clone, Copy)]
pub struct WorkspaceTemplate {
    /// The files.
    pub files: &'static [TemplateFile],
}

/// The starter agent, embedded from `packages/starter-agent/`.
pub const WORKSPACE_TEMPLATE: WorkspaceTemplate = WorkspaceTemplate {
    files: include!(concat!(env!("OUT_DIR"), "/workspace_template.rs")),
};

/// Who the agent is, written into its settings and identity when the repo is
/// created.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PersonaSeed {
    /// Creating admin's Macro user ID: the agent's owner, the only account
    /// that gives it orders.
    #[serde(default)]
    pub creator_id: Option<MacroUserIdStr<'static>>,
    /// Display name.
    pub name: String,
    /// What the agent is responsible for.
    pub job_description: String,
    /// How the agent behaves and talks.
    pub personality: String,
    /// The call voice chosen at invite; `None` keeps the template's default.
    #[serde(default)]
    pub voice: Option<VoiceModel>,
}

/// One file of a new repo's initial commit, rendered for one agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedFile {
    /// Path inside the repo.
    pub path: &'static str,
    /// File contents.
    pub contents: String,
    /// Whether git records it as executable.
    pub executable: bool,
}

/// Why a template could not be rendered for an agent.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    /// The seed names no owner, and an agent without one obeys nobody.
    #[error("the persona seed has no creator to own the agent")]
    MissingCreator,
    /// The template has no settings example to render `agent.json` from.
    #[error("the template has no {SETTINGS_EXAMPLE_PATH}")]
    MissingSettingsExample,
    /// The settings example is not a JSON object.
    #[error("the template's settings example is invalid: {0}")]
    InvalidSettingsExample(#[from] serde_json::Error),
    /// The invite's description could not be written as JSON.
    #[error("the persona could not be written: {0}")]
    Persona(serde_json::Error),
}

/// The example settings the template ships; rendered into `agent.json`.
const SETTINGS_EXAMPLE_PATH: &str = "agent.example.json";
/// The agent's settings: who it is in Macro, its owner, its git identity.
pub(crate) const SETTINGS_PATH: &str = "agent.json";
/// What the invite said about the agent, as data: the teammate package's
/// identity area words it, until the agent writes its own identity.
pub(crate) const PERSONA_PATH: &str = "config/persona.json";
/// The zone wall-clock times mean until the agent learns its owner's.
const DEFAULT_TIME_ZONE: &str = "UTC";

impl WorkspaceTemplate {
    /// The template's files for one agent: its settings in `agent.json` and,
    /// when the invite described it, that description in
    /// `config/persona.json`. An invite with no job and no personality writes
    /// none, so the agent asks its owner.
    pub fn render(
        &self,
        agent: &MacroUserIdStr<'_>,
        seed: &PersonaSeed,
    ) -> Result<Vec<RenderedFile>, RenderError> {
        let owner = seed
            .creator_id
            .as_ref()
            .ok_or(RenderError::MissingCreator)?;
        let example = self
            .files
            .iter()
            .find(|file| file.path == SETTINGS_EXAMPLE_PATH)
            .ok_or(RenderError::MissingSettingsExample)?;
        let mut settings: serde_json::Map<String, serde_json::Value> =
            serde_json::from_str(example.contents)?;
        settings.insert("owner".into(), owner.as_ref().into());
        settings.insert("me".into(), agent.as_ref().into());
        settings.insert("name".into(), seed.name.clone().into());
        settings.insert("email".into(), agent.email_str().into());
        settings.insert("timeZone".into(), DEFAULT_TIME_ZONE.into());

        let mut files: Vec<RenderedFile> = self
            .files
            .iter()
            .filter(|file| file.path != SETTINGS_EXAMPLE_PATH)
            .filter(|file| seed.voice.is_none() || file.path != VOICE_PATH)
            .map(|file| RenderedFile {
                path: file.path,
                contents: file.contents.to_owned(),
                executable: file.executable,
            })
            .collect();
        files.push(RenderedFile {
            path: SETTINGS_PATH,
            contents: format!("{}\n", serde_json::to_string_pretty(&settings)?),
            executable: false,
        });
        if let Some(model) = &seed.voice {
            files.push(RenderedFile {
                path: VOICE_PATH,
                contents: VoiceConfig {
                    model: model.clone(),
                }
                .to_file_contents()?,
                executable: false,
            });
        }
        if let Some(persona) = PersonaFile::of(seed) {
            files.push(RenderedFile {
                path: PERSONA_PATH,
                contents: format!(
                    "{}\n",
                    serde_json::to_string_pretty(&persona).map_err(RenderError::Persona)?
                ),
                executable: false,
            });
        }
        Ok(files)
    }
}

/// `config/persona.json`: what the invite said about the agent, trimmed.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PersonaFile<'seed> {
    job_description: &'seed str,
    personality: &'seed str,
}

impl<'seed> PersonaFile<'seed> {
    /// The invite's description, or none when it only named the agent.
    fn of(seed: &'seed PersonaSeed) -> Option<Self> {
        let persona = Self {
            job_description: seed.job_description.trim(),
            personality: seed.personality.trim(),
        };
        if persona.job_description.is_empty() && persona.personality.is_empty() {
            return None;
        }
        Some(persona)
    }
}

#[cfg(test)]
mod test;
