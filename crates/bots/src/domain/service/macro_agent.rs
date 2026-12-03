//! The built-in Macro agent's team defaults.
//!
//! Macro is the registry's system bot (`bot_id::MACRO_NEW_BOT_ID`), not a
//! `bots` row, so nobody can delete or rename it. What a team may set is its
//! default instructions, which every Macro session of its members reads.

use super::*;
use crate::domain::models::{
    MACRO_INSTRUCTIONS_AGENT_REFUSAL, MAX_MACRO_AGENT_INSTRUCTIONS_CHARS, MacroAgentSettings,
    TeamMacroAgent, UpdateMacroAgentRequest,
};

/// The domain of an agent teammate's synthetic address
/// (`team_agents::domain::models::AGENT_EMAIL_DOMAIN`, which bots does not
/// depend on).
const AGENT_EMAIL_DOMAIN: &str = "agents.macro.invalid";

/// Whether `user` is an agent teammate's account. An agent teammate is a team
/// member signing in with its own key, so neither its team membership nor its
/// credential's attribution tells it apart from a person.
fn is_agent_account(user: &MacroUserIdStr<'_>) -> bool {
    user.as_ref()
        .rsplit_once('@')
        .is_some_and(|(_, domain)| domain.eq_ignore_ascii_case(AGENT_EMAIL_DOMAIN))
}

/// What a team's stored Macro row looks like to one of its members.
fn member_settings(team: TeamMacroAgent) -> MacroAgentSettings {
    let (instructions, updated_at) = match team.instructions {
        Some(stored) => (Some(stored.instructions), Some(stored.updated_at)),
        None => (None, None),
    };
    MacroAgentSettings {
        team_id: Some(team.team_id),
        instructions,
        editable: true,
        updated_at,
    }
}

/// The instructions to store, `None` to clear them: blank text is "none".
fn instructions_to_store(req: UpdateMacroAgentRequest) -> Result<Option<String>, BotError> {
    if req.instructions.chars().count() > MAX_MACRO_AGENT_INSTRUCTIONS_CHARS {
        return Err(BotError::BadRequest(format!(
            "Macro's instructions must be at most {MAX_MACRO_AGENT_INSTRUCTIONS_CHARS} characters"
        )));
    }
    if req.instructions.trim().is_empty() {
        return Ok(None);
    }
    Ok(Some(req.instructions))
}

impl<R, B, T, C> BotServiceImpl<R, B, T, C>
where
    R: BotRepo,
{
    // The caller's id is an email, so it stays off the span.
    #[tracing::instrument(skip_all, err, fields(team_id = tracing::field::Empty))]
    pub(super) async fn read_macro_agent(
        &self,
        caller: MacroUserIdStr<'static>,
    ) -> Result<MacroAgentSettings, BotError> {
        let team = self
            .repo
            .macro_agent_for_user(caller)
            .await
            .map_err(|err| BotError::Repo(err.into()))?;
        let Some(team) = team else {
            return Ok(MacroAgentSettings {
                team_id: None,
                instructions: None,
                editable: false,
                updated_at: None,
            });
        };
        tracing::Span::current().record("team_id", tracing::field::display(team.team_id));
        Ok(member_settings(team))
    }

    // Never records the instructions: they are the team's content.
    #[tracing::instrument(
        skip_all,
        err,
        fields(team_id = tracing::field::Empty, cleared = tracing::field::Empty)
    )]
    pub(super) async fn write_macro_agent(
        &self,
        caller: MacroUserIdStr<'static>,
        req: UpdateMacroAgentRequest,
    ) -> Result<MacroAgentSettings, BotError> {
        // The instructions shape every teammate's Macro, so an agent never
        // writes them: an injected instruction would stay in all of them.
        if is_agent_account(&caller) {
            return Err(BotError::Forbidden(MACRO_INSTRUCTIONS_AGENT_REFUSAL));
        }
        let instructions = instructions_to_store(req)?;
        let team = self
            .repo
            .macro_agent_for_user(caller)
            .await
            .map_err(|err| BotError::Repo(err.into()))?
            .ok_or(BotError::Unauthorized)?;
        let span = tracing::Span::current();
        span.record("team_id", tracing::field::display(team.team_id));
        span.record("cleared", instructions.is_none());
        let stored = self
            .repo
            .set_macro_agent_instructions(team.team_id, instructions)
            .await
            .map_err(|err| BotError::Repo(err.into()))?;
        Ok(member_settings(stored))
    }
}
