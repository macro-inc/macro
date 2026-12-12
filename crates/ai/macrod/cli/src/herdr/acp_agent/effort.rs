//! Session-side reasoning-effort controls translated through the adapter's
//! guarded native picker. Zero harness-specific branches.

use macrod_core::adapter::{EffortCommand, EffortSetting, ModelEffortPreset};
use macrod_core::domain::{ModelSlug, ReasoningEffort, ScreenSnapshot};

use super::models::same_session;
use super::*;

pub(super) const CONFIG_ID: &str = "reasoning_effort";

impl Adapter {
    /// Return the complete ACP snapshot consumed by Macro's model/effort menu.
    /// Until the native footer confirms an effort, don't guess from defaults.
    pub(super) fn session_options(&self, session: &Session) -> Value {
        let model = lock(&session.model).clone();
        let mut options = self.model_options(&model);
        let adapter = self.adapter();
        if adapter.supports_effort_config()
            && let Some(current) = lock(&session.effort).as_deref()
            && let Ok(slug) = ModelSlug::try_new(&model)
            && let Some(preset) = self.effort_preset(&slug)
        {
            let mut choices: Vec<_> = preset
                .supported_levels
                .iter()
                .map(|level| json!({"value": level.as_str(), "name": level.display_name()}))
                .collect();
            if !choices.is_empty() {
                if !choices.iter().any(|choice| choice["value"] == current) {
                    choices.push(json!({"value": current, "name": current}));
                }
                options
                    .as_array_mut()
                    .expect("model options are an array")
                    .push(json!({
                        "id": CONFIG_ID,
                        "name": "Reasoning effort",
                        "category": "thought_level",
                        "type": "select",
                        "currentValue": current,
                        "options": choices,
                    }));
            }
        }
        options
    }

    fn effort_preset(&self, model: &ModelSlug) -> Option<ModelEffortPreset> {
        let raw_json = self.read_models_cache_raw()?;
        self.adapter().parse_model_effort_preset(&raw_json, model)
    }

    pub(super) async fn set_effort(&self, session: &Session, value: &str) -> Result<Value, Error> {
        let requested = EffortSetting::parse(value).ok_or_else(|| {
            invalid_params("unknown effort; use /effort to see the session's choices")
        })?;
        tokio::time::timeout(Duration::from_secs(20), async {
            if session.prompt_pending.load(Ordering::SeqCst) {
                return Err(invalid_params("cannot change effort during a turn"));
            }
            let guard = tokio::time::timeout(Duration::from_secs(3), session.live.lock())
                .await
                .map_err(|_| invalid_params("native session is busy; retry the selection"))?;
            if session.prompt_pending.load(Ordering::SeqCst) {
                return Err(invalid_params("cannot change effort during a turn"));
            }
            let live = guard.as_ref().ok_or_else(|| {
                invalid_params("start the native session before selecting effort")
            })?;
            self.apply_effort_command(session, live, EffortCommand::Change(requested))
                .await?;
            Ok(json!({"configOptions": self.session_options(session)}))
        })
        .await
        .map_err(|_| {
            internal_error("effort change was not confirmed; check the native session in Herdr")
        })?
    }

    pub(super) async fn apply_effort_command(
        &self,
        session: &Session,
        live: &Live,
        command: EffortCommand,
    ) -> Result<String, Error> {
        let adapter = self.adapter();
        let herdr = self
            .herdr
            .as_ref()
            .ok_or_else(|| internal_error("Herdr is unavailable"))?;
        let info = herdr.agent_info(&live.name).await?;
        if !same_session(session, &info) || !info.status.is_idle() {
            return Err(invalid_params(
                "finish the current native turn or dialog before changing effort",
            ));
        }
        let screen = ScreenSnapshot::new(herdr.read_agent(&live.name).await?);
        let footer = adapter.parse_status_footer(&screen).ok_or_else(|| {
            invalid_params(
                "cannot read Codex's active model and effort; return to its composer in Herdr",
            )
        })?;
        let current = footer
            .effort
            .ok_or_else(|| {
                invalid_params(
                    "cannot read Codex's active model and effort; return to its composer in Herdr",
                )
            })?
            .as_str();
        let preset = self.effort_preset(&footer.model);
        let choices: Vec<&'static str> = preset
            .as_ref()
            .map(|preset| {
                preset
                    .supported_levels
                    .iter()
                    .map(|level| level.as_str())
                    .collect()
            })
            .unwrap_or_default();
        let requested = match command {
            EffortCommand::Status => {
                self.report_settings(session, live, footer.model.as_str(), Some(current))?;
                let options = if choices.is_empty() {
                    "Use /effort <level>, e.g. /effort high. The native picker validates availability."
                        .to_owned()
                } else {
                    format!(
                        "Available: {}. Use /effort <level> or /effort default.",
                        choices.join(", ")
                    )
                };
                return Ok(format!(
                    "{} is using **{}** with **{current}** effort. {options}",
                    adapter.display_name(),
                    footer.model,
                ));
            }
            EffortCommand::Change(setting) => setting,
        };
        let wanted: ReasoningEffort = match requested {
            EffortSetting::Default => preset
                .as_ref()
                .and_then(|preset| preset.default_level)
                .ok_or_else(|| {
                    invalid_params(
                        "Codex's default effort is unavailable; choose an explicit level",
                    )
                })?,
            EffortSetting::Level(level) => level,
        };
        if !choices.is_empty() && !choices.contains(&wanted.as_str()) && current != wanted.as_str()
        {
            return Err(invalid_params(format!(
                "{} supports: {}",
                footer.model,
                choices.join(", ")
            )));
        }
        if current != wanted.as_str() {
            self.native_selection(session, live, &footer.model, Some(wanted))
                .await?;
        }
        self.report_settings(session, live, footer.model.as_str(), Some(wanted.as_str()))?;
        Ok(format!(
            "{} is now using **{}** effort with **{}**.",
            adapter.display_name(),
            wanted,
            footer.model,
        ))
    }
}

#[cfg(test)]
mod test;
