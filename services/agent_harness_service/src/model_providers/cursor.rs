//! Cursor model discovery adapter.

use agent_harness_core::error::HarnessError;
use agent_harness_outbound::cursor::CursorApiKeys;
use cursor_cloud_agents_core::error::CredentialRejected;
use cursor_cloud_agents_core::model_options::cursor_model_config_options;
use cursor_cloud_agents_core::ports::CursorAgents;
use macro_user_id::user_id::MacroUserIdStr;
use {
    agent_harness_core::capability_discovery::CapabilityProbeError,
    agent_harness_core::capability_discovery::RawCapabilityProbe,
};
use {
    agent_harness_core::model_load::CursorModelProbe,
    agent_harness_core::model_load::ModelProbeError, agent_harness_core::model_load::RawModelProbe,
};
use {
    cursor_cloud_agents_outbound::api::ApiKey, cursor_cloud_agents_outbound::api::CursorClient,
    cursor_cloud_agents_outbound::api::CursorConfig,
};

#[cfg(test)]
mod test;

/// Whether Cursor refused the caller's key itself, which only they can fix.
fn is_credential_rejection(error: &rootcause::Report) -> bool {
    let rejected = error.downcast_current_context::<CredentialRejected>();
    if let Some(rejected) = rejected {
        tracing::warn!(
            status = rejected.status,
            detail = %rejected.detail,
            "cursor refused the caller's connected key"
        );
    }
    rejected.is_some()
}

/// Cursor catalog adapter resolving one caller's key for every request.
pub struct CursorModels<Keys> {
    keys: Keys,
    base_url: String,
}

impl<Keys> CursorModels<Keys> {
    /// Build an adapter over the per-user key source and Cursor API.
    pub fn new(keys: Keys, base_url: String) -> Self {
        Self { keys, base_url }
    }
}

impl<Keys> CursorModelProbe for CursorModels<Keys>
where
    Keys: CursorApiKeys,
{
    async fn probe(
        &self,
        caller: &MacroUserIdStr<'static>,
    ) -> Result<RawModelProbe, ModelProbeError> {
        let config = self
            .keys
            .resolve(caller)
            .await
            .map_err(|error| match error {
                HarnessError::CursorNotConnected => ModelProbeError::Disconnected,
                error => ModelProbeError::Failed(error.to_string()),
            })?;
        let client = CursorClient::new(CursorConfig {
            api_key: ApiKey::new(config.key.expose()),
            base_url: self.base_url.clone(),
            model: None,
            starting_ref: "main".to_owned(),
            record_dir: None,
        })
        .map_err(|error| ModelProbeError::Failed(error.to_string()))?;
        let models = client.list_models().await.map_err(|error| {
            if is_credential_rejection(&error) {
                ModelProbeError::CredentialRejected(CredentialRejected::USER_MESSAGE.to_owned())
            } else {
                ModelProbeError::Failed(error.to_string())
            }
        })?;
        let current = config
            .default_model_id
            .filter(|current| models.iter().any(|model| model.id == *current));
        Ok(RawModelProbe::Options(cursor_model_config_options(
            &models, current,
        )))
    }
}

impl<Keys: CursorApiKeys> agent_harness_core::capability_discovery::CapabilityProbe
    for CursorModels<Keys>
{
    type Target = MacroUserIdStr<'static>;
    async fn probe(
        &self,
        caller: &Self::Target,
        model: Option<&str>,
    ) -> Result<RawCapabilityProbe, CapabilityProbeError> {
        let config = self
            .keys
            .resolve(caller)
            .await
            .map_err(|error| match error {
                HarnessError::CursorNotConnected => CapabilityProbeError::Disconnected,
                error => CapabilityProbeError::Failed(error.to_string()),
            })?;
        let client = CursorClient::new(CursorConfig {
            api_key: ApiKey::new(config.key.expose()),
            base_url: self.base_url.clone(),
            model: None,
            starting_ref: "main".to_owned(),
            record_dir: None,
        })
        .map_err(|error| CapabilityProbeError::Failed(error.to_string()))?;
        let models = client.list_models().await.map_err(|error| {
            if is_credential_rejection(&error) {
                CapabilityProbeError::CredentialRejected(
                    CredentialRejected::USER_MESSAGE.to_owned(),
                )
            } else {
                CapabilityProbeError::Failed(error.to_string())
            }
        })?;
        let selected = model.or(config.default_model_id.as_deref());
        let current = match selected {
            Some(id) => {
                let model = models
                    .iter()
                    .find(|model| model.id == id)
                    .ok_or_else(|| CapabilityProbeError::Failed("unsupported model".to_owned()))?;
                // What a new session on this model starts on: the account's
                // effort applies to the account's model alone.
                let default_effort = config
                    .default_effort
                    .as_deref()
                    .filter(|_| config.default_model_id.as_deref() == Some(id));
                Some(model.choice_with_preferred_effort(default_effort))
            }
            None => models
                .iter()
                .find(|model| model.id == "default")
                .map(|model| model.default_choice()),
        };
        Ok(RawCapabilityProbe::Options(
            cursor_cloud_agents_core::model_options::cursor_session_config_options(
                &models,
                current.as_ref(),
            ),
        ))
    }
}
