//! The port team deletion uses to release a team's Macro computers.

/// Releases a team's computers ahead of its deletion.
#[async_trait::async_trait]
pub trait TeamComputers: Send + Sync {
    async fn release_team(&self, team_id: uuid::Uuid) -> Result<(), rootcause::Report>;
}

#[async_trait::async_trait]
impl<Repo, Time> TeamComputers for hosted_runtimes_core::service::TeamComputerRelease<Repo, Time>
where
    Repo: hosted_runtimes_core::ports::ComputerRepo,
    Time: hosted_runtimes_core::service::Clock,
{
    async fn release_team(&self, team_id: uuid::Uuid) -> Result<(), rootcause::Report> {
        hosted_runtimes_core::service::TeamComputerRelease::release_team(self, team_id)
            .await
            .map_err(|error| rootcause::Report::new(error).into_dynamic())
    }
}
