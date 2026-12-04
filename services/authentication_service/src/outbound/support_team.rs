//! Finds a Macro support member's team through the teams repository.

use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, prelude::ResultExt};
use teams::domain::team_repo::TeamRepository;
use uuid::Uuid;

use crate::service::team_support_channel::SupportTeamLookup;

/// [`SupportTeamLookup`] over the teams repository.
pub(crate) struct RepositorySupportTeam<TR>(TR);

impl<TR> RepositorySupportTeam<TR> {
    pub(crate) fn new(teams: TR) -> Self {
        Self(teams)
    }
}

impl<TR: TeamRepository> SupportTeamLookup for RepositorySupportTeam<TR> {
    async fn team_of(&self, user: &MacroUserIdStr<'_>) -> Result<Option<Uuid>, Report> {
        // A person is on at most one team.
        let teams = self
            .0
            .get_user_teams(user)
            .await
            .context("unable to read the support member's team")?;
        Ok(teams.first().map(|team| *team.id()))
    }
}
