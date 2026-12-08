//! Authorization adapter for registered harness model discovery.

use harness_id::HarnessId;
use harnesses_core::ports::HarnessService;
use macro_user_id::user_id::MacroUserIdStr;
use {
    agent_harness_core::model_load::HarnessModelAccess,
    agent_harness_core::model_load::HarnessModelReach,
};

/// Visibility adapter backed by the harness domain's existing list policy.
pub struct VisibleHarnessAccess<Harnesses> {
    harnesses: Harnesses,
}

impl<Harnesses> VisibleHarnessAccess<Harnesses> {
    /// Build an access adapter over the harness service.
    pub fn new(harnesses: Harnesses) -> Self {
        Self { harnesses }
    }
}

impl<Harnesses> HarnessModelAccess for VisibleHarnessAccess<Harnesses>
where
    Harnesses: HarnessService,
{
    async fn reach(
        &self,
        caller: &MacroUserIdStr<'static>,
        harness: HarnessId,
    ) -> Result<HarnessModelReach, String> {
        let visible = self
            .harnesses
            .list_harnesses(caller.clone())
            .await
            .map_err(|error| error.to_string())?;
        Ok(
            match visible.iter().find(|candidate| candidate.id == harness) {
                None => HarnessModelReach::Forbidden,
                Some(found) if found.connected => HarnessModelReach::Connected,
                Some(_) => HarnessModelReach::Disconnected,
            },
        )
    }
}
