//! The default instructions a user's team gave the built-in Macro agent.
//!
//! Macro (`bot_id::MACRO_NEW_BOT_ID`) is a registry bot, not a persisted
//! agent, so it has no instructions of its own on the session row. A team
//! may set defaults for it instead; every turn of a Macro session reads its
//! owner's team's current ones, so an edit reaches live sessions on their
//! next turn and warm sessions stay interchangeable.

use std::{future::Future, pin::Pin};

use macro_user_id::user_id::MacroUserIdStr;

/// Why the team's instructions could not be read. Says only its kind: the
/// instructions are the team's content.
#[derive(Debug, thiserror::Error)]
#[error("the team's Macro instructions could not be read")]
pub struct TeamInstructionsUnavailable;

/// Reads the Macro instructions of a user's team. Object-safe so the engine
/// holds it erased.
pub trait TeamMacroInstructions: Send + Sync + 'static {
    /// The instructions of `owner`'s team, or `None` when they are on no team
    /// or it set none.
    fn team_instructions<'a>(
        &'a self,
        owner: &'a MacroUserIdStr<'static>,
    ) -> Pin<
        Box<dyn Future<Output = Result<Option<String>, TeamInstructionsUnavailable>> + Send + 'a>,
    >;
}

/// No team instructions: tests, and hosts without the bots database.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoTeamInstructions;

impl TeamMacroInstructions for NoTeamInstructions {
    fn team_instructions<'a>(
        &'a self,
        _owner: &'a MacroUserIdStr<'static>,
    ) -> Pin<
        Box<dyn Future<Output = Result<Option<String>, TeamInstructionsUnavailable>> + Send + 'a>,
    > {
        Box::pin(async { Ok(None) })
    }
}
