//! The default instructions a user's team gave the Macro agent, read from
//! the bots repository for the in-process runtime's Macro turns.

use std::{future::Future, pin::Pin};

use agent_inmem::domain::team_instructions::{TeamInstructionsUnavailable, TeamMacroInstructions};
use bots::domain::ports::MacroAgentInstructions;
use bots::outbound::pg_bots_repo::PgBotsRepo;
use macro_user_id::user_id::MacroUserIdStr;

/// Reads a team's Macro instructions through bots' trusted port.
pub(crate) struct PgTeamMacroInstructions {
    repo: PgBotsRepo,
}

impl PgTeamMacroInstructions {
    pub(crate) fn new(repo: PgBotsRepo) -> Self {
        Self { repo }
    }
}

impl TeamMacroInstructions for PgTeamMacroInstructions {
    fn team_instructions<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
    ) -> Pin<
        Box<dyn Future<Output = Result<Option<String>, TeamInstructionsUnavailable>> + Send + 'a>,
    > {
        Box::pin(async move {
            self.repo
                .team_instructions(owner.clone())
                .await
                .map_err(|error| {
                    tracing::warn!(error = ?error, "team Macro instructions query failed");
                    TeamInstructionsUnavailable
                })
        })
    }
}
