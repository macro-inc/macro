//! A private channel shared by the people on a team and its support team.

use super::{
    ChannelEvent, ChannelEventDispatcher, ChannelServiceImpl, ChannelType, MacroUserIdStr, Sender,
    Uuid,
};
use crate::models::CreatedChannel;

/// The new channel and the team owner to welcome.
pub struct TeamSupportChannel {
    /// Channel with its initial human roster.
    pub channel: CreatedChannel,
    /// Display name shared with the creation event.
    pub name: String,
    /// Owner of the customer team.
    pub owner: MacroUserIdStr<'static>,
}

/// Atomic creation against the current rosters of both teams.
pub trait TeamSupportRepo: Send + Sync {
    /// Only the caller that opens the channel receives a welcome target.
    fn open_team_support(
        &self,
        team_id: Uuid,
        member: &MacroUserIdStr<'_>,
        sender: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = anyhow::Result<Option<TeamSupportChannel>>> + Send;
}

impl<R: TeamSupportRepo, E: ChannelEventDispatcher, P, F> ChannelServiceImpl<R, E, P, F> {
    /// Open support once a second person has joined. No public creation route.
    #[tracing::instrument(skip_all, fields(%team_id, channel_id = tracing::field::Empty), err)]
    pub async fn open_team_support(
        &self,
        team_id: Uuid,
        member: &MacroUserIdStr<'_>,
        sender: &MacroUserIdStr<'_>,
    ) -> anyhow::Result<Option<(Uuid, MacroUserIdStr<'static>)>> {
        let Some(TeamSupportChannel {
            channel,
            name,
            owner,
        }) = self.repo.open_team_support(team_id, member, sender).await?
        else {
            return Ok(None);
        };

        tracing::Span::current().record("channel_id", tracing::field::display(channel.id));
        self.events.dispatch(ChannelEvent::ChannelCreated {
            channel_id: channel.id,
            actor: Sender::new_from_bot(bot_id::MACRO_SYSTEM_BOT_ID),
            on_behalf_of: Some(owner.clone()),
            channel_type: ChannelType::Private,
            channel_name: Some(name),
            participant_user_ids: channel.participant_user_ids,
        });
        Ok(Some((channel.id, owner)))
    }
}
