//! Teams' team-channel port, served by the channels domain.

use std::collections::HashSet;

use crate::{
    api::context::{ChannelServiceType, EntityAccessServiceType},
    service::user::support_channel_welcome::{
        AuthorizedSupportChannelMessages, post_team_welcome, team_support_sender,
    },
};

use macro_user_id::user_id::MacroUserIdStr;
use teams_core::team_channels::TeamChannels;
use uuid::Uuid;
use {
    channels_core::models::CreateChannelRequest, channels_core::models::CreateChannelType,
    channels_core::models::Sender, channels_core::ports::ChannelMutationErr,
    channels_core::ports::ChannelService,
};

#[cfg(test)]
mod test;

/// The channel service, in the terms the team service needs.
#[derive(Clone)]
pub(crate) struct ChannelServiceTeamChannels {
    pub(crate) channels: ChannelServiceType,
    pub(crate) messages: AuthorizedSupportChannelMessages<EntityAccessServiceType>,
}

/// The team channel a team gets on creation: owned by its owner, and
/// auto-joined by every member.
fn team_channel_request(
    team_id: Uuid,
    name: String,
    owner: MacroUserIdStr<'static>,
) -> CreateChannelRequest {
    CreateChannelRequest {
        name: Some(name),
        channel_type: CreateChannelType::Team,
        team_id: Some(team_id),
        auto_join_team: true,
        participants: HashSet::from([owner]),
    }
}

impl TeamChannels for ChannelServiceTeamChannels {
    type Err = ChannelMutationErr;

    async fn create_team_channel(
        &self,
        team_id: Uuid,
        name: String,
        owner: MacroUserIdStr<'static>,
    ) -> Result<(), ChannelMutationErr> {
        self.channels
            .create_channel(
                Sender::new_from_user(owner.clone()),
                None,
                team_channel_request(team_id, name, owner),
            )
            .await
            .map(|_| ())
    }

    async fn welcome_team_member(
        &self,
        team_id: Uuid,
        member: &MacroUserIdStr<'_>,
    ) -> Result<(), rootcause::Report> {
        let sender = team_support_sender()?;
        if let Some((channel_id, owner)) = self
            .channels
            .open_team_support(team_id, member, &sender)
            .await
            .map_err(|error| rootcause::report!("{error:#}"))?
        {
            post_team_welcome(&self.messages, sender, channel_id, owner).await?;
        }
        Ok(())
    }

    async fn join_team_channels(
        &self,
        team_id: &Uuid,
        user: &MacroUserIdStr<'_>,
    ) -> Result<(), ChannelMutationErr> {
        self.channels.auto_join_by_team_id(team_id, user).await
    }

    async fn leave_team_channels(
        &self,
        team_id: &Uuid,
        user: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Uuid>, ChannelMutationErr> {
        self.channels.leave_by_team_id(team_id, user).await
    }

    async fn restore_channel_memberships(
        &self,
        user: &MacroUserIdStr<'_>,
        channel_ids: &[Uuid],
    ) -> Result<(), ChannelMutationErr> {
        self.channels
            .restore_by_channel_ids(user, channel_ids)
            .await
    }
}
