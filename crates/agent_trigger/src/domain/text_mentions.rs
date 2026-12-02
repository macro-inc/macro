//! Typed `@handle`s and the rollouts that gate them.
//!
//! A post can reach a first-party bot by naming its handle as plain text
//! (`messages::domain::mentions::text_mentioned_bot_ids`). Unlike a chip,
//! which the app offers only to people in the bot's rollout, anyone can type
//! a handle, so each typed mention is checked against the rollout here.

use async_trait::async_trait;
use bot_id::BotId;
use macro_user_id::user_id::MacroUserIdStr;

/// Whether a person may reach a bot by typing its handle.
///
/// Held as `Arc<dyn TextMentionRollout>` on the trigger service, so the
/// trait is object-safe through `async_trait`.
#[async_trait]
pub trait TextMentionRollout: Send + Sync + 'static {
    /// Whether `user`'s typed handle reaches `bot`. An unknown answer
    /// (a flag service that fails) is no.
    async fn reaches(&self, user: &MacroUserIdStr<'static>, bot: BotId) -> bool;
}

/// For hosts with no rollout source: typed handles reach no one, and only
/// chips start sessions.
pub struct NoTextMentions;

#[async_trait]
impl TextMentionRollout for NoTextMentions {
    async fn reaches(&self, _user: &MacroUserIdStr<'static>, _bot: BotId) -> bool {
        false
    }
}
