//! In-memory model discovery adapter.

use agent_inmem_core::model_access::InMemModelAccess;
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use std::sync::Arc;
use {
    agent_harness_core::capability_discovery::CapabilityProbeError,
    agent_harness_core::capability_discovery::RawCapabilityProbe,
};

use agent_inmem_core::engine::TurnEngine;
use {
    agent_harness_core::model_load::InMemoryModelProbe,
    agent_harness_core::model_load::ModelProbeError, agent_harness_core::model_load::RawModelProbe,
};

/// In-memory catalog adapter over the same engine used for turns.
pub struct InMemoryModels {
    engine: Option<Arc<dyn TurnEngine>>,
    current: String,
    access: Arc<dyn InMemModelAccess>,
}

impl InMemoryModels {
    /// Build an adapter over the optional in-memory engine.
    pub fn new(
        engine: Option<Arc<dyn TurnEngine>>,
        current: String,
        access: Arc<dyn InMemModelAccess>,
    ) -> Self {
        Self {
            engine,
            current,
            access,
        }
    }
}

impl InMemoryModelProbe for InMemoryModels {
    async fn probe(
        &self,
        caller: &MacroUserIdStr<'static>,
    ) -> Result<RawModelProbe, ModelProbeError> {
        let Some(engine) = &self.engine else {
            return Ok(RawModelProbe::Unsupported);
        };
        let access = self
            .access
            .access(&Owner::User(caller.clone()))
            .await
            .map_err(|error| ModelProbeError::Failed(error.to_string()))?;
        Ok(RawModelProbe::Options(
            agent_inmem_core::model_options::model_config_options(
                access.default_model(&self.current),
                &access.models(engine.supported_models()),
            ),
        ))
    }
}

impl agent_harness_core::capability_discovery::CapabilityProbe for InMemoryModels {
    type Target = MacroUserIdStr<'static>;
    async fn probe(
        &self,
        caller: &MacroUserIdStr<'static>,
        model: Option<&str>,
    ) -> Result<RawCapabilityProbe, CapabilityProbeError> {
        let Some(engine) = &self.engine else {
            return Ok(RawCapabilityProbe::Unsupported);
        };
        let access = self
            .access
            .access(&Owner::User(caller.clone()))
            .await
            .map_err(|error| CapabilityProbeError::Failed(error.to_string()))?;
        let current = access.default_model(model.unwrap_or(&self.current));
        if !engine.supported_models().contains(&current) {
            return Err(CapabilityProbeError::Failed("unsupported model".to_owned()));
        }
        Ok(RawCapabilityProbe::Options(
            agent_inmem_core::model_options::model_config_options(
                current,
                &access.models(engine.supported_models()),
            ),
        ))
    }
}
