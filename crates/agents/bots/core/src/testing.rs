//! Test doubles the adapters' tests share.

use harness_id::HarnessId;
use harnesses::domain::ports::{HarnessError, HarnessTeamAgents};
use macro_user_id::user_id::MacroUserIdStr;

/// The harnesses that are agent teammates' computers, all run by Ada.
#[derive(Debug, Clone, Default)]
pub struct TeamAgentHarnesses(pub Vec<HarnessId>);

impl HarnessTeamAgents for TeamAgentHarnesses {
    async fn harness_team_agent(
        &self,
        harness_id: HarnessId,
    ) -> Result<Option<MacroUserIdStr<'static>>, HarnessError> {
        Ok(self
            .0
            .contains(&harness_id)
            .then(|| MacroUserIdStr::try_from("macro|agent@example.com".to_owned()).unwrap()))
    }
}
