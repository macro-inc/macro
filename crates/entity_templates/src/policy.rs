//! Shared personal and team template authorization and revision policy.
#[cfg(test)]
mod test;

use std::future::Future;
use uuid::Uuid;

/// Current Teams-owned membership facts relevant to template management.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeamAccess {
    /// A current team member.
    Member,
    /// A current team admin or owner.
    Admin,
}

/// Authoritative current membership supplied by the Teams domain.
pub trait Membership: Send + Sync {
    /// Membership lookup failure.
    type Err: std::error::Error + Send + Sync + 'static;
    /// Read the actor's current role from primary storage.
    fn access(
        &self,
        user: &str,
        team: Uuid,
    ) -> impl Future<Output = Result<Option<TeamAccess>, Self::Err>> + Send;
}

/// Immutable personal or team ownership plus nullable creator attribution.
#[derive(Debug, Clone, Copy)]
pub struct Ownership<'a> {
    /// Personal owner, absent for team templates.
    pub user_id: Option<&'a str>,
    /// Owning team, absent for personal templates.
    pub team_id: Option<Uuid>,
    /// Original creator, cleared on account deletion.
    pub creator_id: Option<&'a str>,
}

impl Ownership<'_> {
    /// A personal owner or a current member of the owning team can read.
    pub fn visible_to(&self, user: &str, role: Option<TeamAccess>) -> bool {
        if self.team_id.is_some() {
            role.is_some()
        } else {
            self.user_id == Some(user)
        }
    }

    /// A personal owner or current creator/admin of the team can manage.
    pub fn can_manage(&self, user: &str, role: Option<TeamAccess>) -> bool {
        if self.team_id.is_none() {
            return self.user_id == Some(user);
        }
        role.is_some() && (self.creator_id == Some(user) || role == Some(TeamAccess::Admin))
    }

    /// Only the same creator and owner can replay an existing creation identity.
    pub fn matches_creation(&self, user: &str, team: Option<Uuid>) -> bool {
        self.creator_id == Some(user)
            && self.team_id == team
            && self.user_id == team.is_none().then_some(user)
    }
}

/// Valid, non-overflowing revisions are required before conditional writes.
pub fn valid_revision(revision: i64, increment: bool) -> bool {
    revision >= 1 && (!increment || revision < i64::MAX)
}
