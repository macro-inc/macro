//! Soup's agent working-branch port, served by the agent changes domain.

use uuid::Uuid;
use {agent_changes_core::model::AgentSessionId, agent_changes_core::ports::SessionBranchReader};
use {
    soup_core::ports::AgentWorkingBranch, soup_core::ports::AgentWorkingBranches,
    soup_core::ports::AgentWorkingBranchesFuture,
};

/// Captured branch facts from the changes store, in Soup's terms.
pub(crate) struct ChangesetWorkingBranches<R>(pub(crate) R);

impl<R: SessionBranchReader> AgentWorkingBranches for ChangesetWorkingBranches<R> {
    fn working_branches<'a>(&'a self, sessions: &'a [Uuid]) -> AgentWorkingBranchesFuture<'a> {
        Box::pin(async move {
            let sessions: Vec<_> = sessions
                .iter()
                .copied()
                .map(AgentSessionId::new_from_uuid)
                .collect();
            let branches = self.0.working_branches(&sessions).await?;
            Ok(branches
                .into_iter()
                .map(|(session, captured)| {
                    (
                        session.as_uuid(),
                        AgentWorkingBranch {
                            repository_url: captured.repository_url,
                            branch: captured.branch,
                        },
                    )
                })
                .collect())
        })
    }
}
