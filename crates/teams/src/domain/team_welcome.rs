//! Welcomes a team the moment it is created, for example by opening a
//! support channel with Macro.
//!
//! What the welcome is belongs to the composition root (it reaches channels
//! and messages this crate does not own); this crate only reports the new
//! team through [`TeamWelcome`].

use std::{future::Future, pin::Pin};

use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

/// A team that was just created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewTeam {
    /// The team's id.
    pub team_id: Uuid,
    /// The team's name.
    pub name: String,
    /// Who created and owns the team.
    pub owner: MacroUserIdStr<'static>,
}

/// A boxed future, so the welcome can be shared as a trait object.
pub type TeamWelcomeFuture<'a> =
    Pin<Box<dyn Future<Output = Result<(), rootcause::Report>> + Send + 'a>>;

/// Welcomes a [`NewTeam`].
pub trait TeamWelcome: std::fmt::Debug + Send + Sync + 'static {
    /// Welcomes the team. Failures are logged by the caller and never undo
    /// the team.
    fn welcome(&self, team: NewTeam) -> TeamWelcomeFuture<'_>;
}

/// Welcomes nobody. The default until a composition root wires one in.
#[derive(Debug)]
pub struct NoOpTeamWelcome;

impl TeamWelcome for NoOpTeamWelcome {
    fn welcome(&self, _team: NewTeam) -> TeamWelcomeFuture<'_> {
        Box::pin(async { Ok(()) })
    }
}
