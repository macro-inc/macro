//! Model configuration translated to the running native TUI. The picker is
//! driven only while its expected screen and session identity still match.
//!
//! Zero harness-specific branches: model caches, footer parsing, picker
//! transitions, and confirmation checks delegate to [`HarnessAdapter`].

use macrod_core::adapter::PickerStage;
use macrod_core::domain::{DEFAULT_MODEL_SLUG, ModelSlug, ReasoningEffort, ScreenSnapshot};

use super::*;

impl Adapter {
    pub(super) fn read_models_cache_raw(&self) -> Option<String> {
        let rel = self.adapter().models_cache_relative_path()?;
        let path = self.home.as_ref()?.join(rel);
        std::fs::read_to_string(path).ok()
    }

    pub(super) fn model_options(&self, current: &str) -> Value {
        let adapter = self.adapter();
        let mut config = config_options(adapter, current);
        if let Some(raw_json) = self.read_models_cache_raw()
            && let Some(cached) = adapter.parse_models_cache(&raw_json)
        {
            let mut choices: Vec<_> = cached
                .into_iter()
                .map(|option| json!({"value": option.id, "name": option.display_name}))
                .collect();
            if !choices.is_empty() {
                if !choices.iter().any(|option| option["value"] == current) {
                    choices.insert(
                        0,
                        json!({
                            "value": current,
                            "name": if current == DEFAULT_MODEL_SLUG {
                                "Native default (resolved when the agent starts)"
                            } else {
                                current
                            },
                        }),
                    );
                }
                config[0]["options"] = json!(choices);
            }
        }
        if current != DEFAULT_MODEL_SLUG {
            // "default" is a launch policy, not a model the live native picker can select.
            if let Some(options) = config[0]["options"].as_array_mut() {
                options.retain(|option| option["value"] != DEFAULT_MODEL_SLUG);
            }
        }
        config
    }

    pub(super) fn report_model(
        &self,
        session: &Session,
        live: &Live,
        model: &str,
    ) -> Result<(), Error> {
        if *lock(&session.model) == model {
            return Ok(());
        }
        self.report_settings(session, live, model, None)
    }

    pub(super) fn report_settings(
        &self,
        session: &Session,
        live: &Live,
        model: &str,
        effort: Option<&str>,
    ) -> Result<(), Error> {
        if *lock(&session.model) == model && lock(&session.effort).as_deref() == effort {
            return Ok(());
        }
        model.clone_into(&mut lock(&session.model));
        *lock(&session.effort) = effort.map(str::to_owned);
        self.save(session, Some(live))?;
        self.notify_update(
            &session.id,
            json!({
                "sessionUpdate": "config_option_update",
                "configOptions": self.session_options(session),
            }),
        );
        Ok(())
    }

    pub(super) async fn sync_model(&self, session: &Session, live: &Live) {
        // Only adapters with a live status footer (e.g. Codex) parse settings
        // from the visible screen before the first turn_context record.
        if !self.adapter().supports_effort_config() {
            return;
        }
        let Some(herdr) = &self.herdr else { return };
        let snapshot = tokio::time::timeout(Duration::from_secs(2), async {
            let info = herdr.agent_info(&live.name).await.ok()?;
            if !same_session(session, &info) {
                return None;
            }
            herdr.read_agent(&live.name).await.ok()
        })
        .await;
        let Ok(Some(raw_screen)) = snapshot else {
            return;
        };
        let screen = ScreenSnapshot::new(raw_screen);
        if let Some(footer) = self.adapter().parse_status_footer(&screen)
            && let Err(error) = self.report_settings(
                session,
                live,
                footer.model.as_str(),
                footer.effort.map(|effort| effort.as_str()),
            )
        {
            tracing::warn!(error = %error.message, "could not save native model");
        }
    }

    pub(super) async fn set_model(
        &self,
        session: &Arc<Session>,
        model: &str,
    ) -> Result<Value, Error> {
        tokio::time::timeout(Duration::from_secs(20), self.apply_model(session, model))
            .await
            .map_err(|_| {
                internal_error("model change was not confirmed; check the native session in Herdr")
            })?
    }

    async fn apply_model(&self, session: &Arc<Session>, model: &str) -> Result<Value, Error> {
        let current = lock(&session.model).clone();
        let slug = ModelSlug::try_new(model).map_err(|_| invalid_params("unsupported model"))?;
        if !self.model_options(&current)[0]["options"]
            .as_array()
            .is_some_and(|options| options.iter().any(|option| option["value"] == model))
        {
            return Err(invalid_params("unsupported model"));
        }
        if session.prompt_pending.load(Ordering::SeqCst) {
            return Err(invalid_params("cannot change model during a turn"));
        }
        let mut guard = tokio::time::timeout(Duration::from_secs(3), session.live.lock())
            .await
            .map_err(|_| invalid_params("native session is busy; retry the selection"))?;
        if session.prompt_pending.load(Ordering::SeqCst) {
            return Err(invalid_params("cannot change model during a turn"));
        }
        let Some(live) = guard.as_mut() else {
            model.clone_into(&mut lock(&session.model));
            *lock(&session.effort) = None;
            self.save(session, None)?;
            return Ok(json!({"configOptions": self.session_options(session)}));
        };
        if slug.is_default_policy() {
            return Err(invalid_params(
                "choose a specific model for a running native session",
            ));
        }
        let herdr = self
            .herdr
            .as_ref()
            .ok_or_else(|| internal_error("Herdr is unavailable"))?;
        let info = herdr.agent_info(&live.name).await?;
        if !same_session(session, &info) || !info.status.is_idle() {
            return Err(invalid_params(
                "finish the current native turn or dialog before changing model",
            ));
        }
        loop {
            let offset = live.cursor.offset();
            self.forward(session, live, &mut None)?;
            if live.cursor.offset() == offset && live.pending.is_empty() {
                break;
            }
        }
        self.sync_model(session, live).await;
        if *lock(&session.model) == model {
            return Ok(json!({"configOptions": self.session_options(session)}));
        }
        let effort = self.native_selection(session, live, &slug, None).await?;
        self.report_settings(session, live, slug.as_str(), effort.as_deref())?;
        Ok(json!({"configOptions": self.session_options(session)}))
    }

    /// Drive only the recognized native picker, verifying the resulting setting.
    pub(super) async fn native_selection(
        &self,
        session: &Session,
        live: &Live,
        model: &ModelSlug,
        effort: Option<ReasoningEffort>,
    ) -> Result<Option<String>, Error> {
        let adapter = self.adapter();
        let prompt = adapter
            .model_switch_prompt(model)
            .ok_or_else(|| invalid_params("model switching is not supported for this harness"))?;
        let herdr = self
            .herdr
            .as_ref()
            .ok_or_else(|| internal_error("Herdr is unavailable"))?;
        let info = herdr.agent_info(&live.name).await?;
        if !same_session(session, &info) || !info.status.is_idle() {
            return Err(invalid_params(
                "finish the current native turn or dialog before changing settings",
            ));
        }
        let before = ScreenSnapshot::new(herdr.read_agent(&live.name).await?);
        let check = herdr.agent_info(&live.name).await?;
        if !same_session(session, &check)
            || info.state_change_seq != check.state_change_seq
            || !check.status.is_idle()
        {
            return Err(invalid_params(
                "native session changed; retry the selection",
            ));
        }
        let poll = TurnPollingPolicy::DEFAULT.poll_interval;
        let uses_picker = adapter.supports_effort_config();
        tokio::time::timeout(Duration::from_secs(15), async {
            herdr.prompt_agent(&live.name, &prompt).await?;
            let mut stage = PickerStage::Model;
            loop {
                tokio::time::sleep(poll).await;
                let info = herdr.agent_info(&live.name).await?;
                if !same_session(session, &info)
                    || !(info.status.is_idle() || info.status == AgentStatus::Blocked)
                {
                    return Err(invalid_params(
                        "native session changed while selecting a model",
                    ));
                }
                let raw_screen = herdr.read_agent(&live.name).await?;
                let screen = ScreenSnapshot::new(raw_screen.clone());
                let ready_to_confirm = !uses_picker || matches!(stage, PickerStage::Confirmation);
                if ready_to_confirm
                    && adapter.confirm_model_change(model, &before, &screen)
                    && effort.is_none_or(|wanted| {
                        adapter.parse_status_footer(&screen).is_some_and(|footer| {
                            footer.effort.map(|e| e.as_str()) == Some(wanted.as_str())
                        })
                    })
                {
                    return Ok(adapter
                        .parse_status_footer(&screen)
                        .and_then(|footer| footer.effort.map(|e| e.as_str().to_owned())));
                }
                if let Some((key, next)) = adapter.next_picker_step(stage, model, effort, &screen) {
                    let check = herdr.agent_info(&live.name).await?;
                    if !same_session(session, &check)
                        || info.state_change_seq != check.state_change_seq
                        || herdr.read_agent(&live.name).await? != raw_screen
                    {
                        return Err(invalid_params(
                            "native model picker changed; retry the selection",
                        ));
                    }
                    let key_str = key.as_herdr_key();
                    herdr.send_keys(&live.name, &[key_str.as_ref()]).await?;
                    stage = next;
                }
            }
        })
        .await
        .map_err(|_| {
            internal_error(
                "model or effort change was not confirmed; check the native picker in Herdr",
            )
        })?
    }
}

pub(super) fn same_session(session: &Session, info: &super::super::cli::AgentInfo) -> bool {
    info.cwd.as_ref().is_none_or(|cwd| cwd == &session.cwd)
        && info
            .session_id
            .as_ref()
            .zip(lock(&session.native_id).as_ref())
            .is_none_or(|(actual, expected)| actual == expected)
}

#[cfg(test)]
mod test;
