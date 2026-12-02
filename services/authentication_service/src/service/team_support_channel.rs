//! The support channel a new team gets with Macro: a channel connected to the
//! team and to Macro's own team, so both rosters stay in it as people join
//! and leave, opened with a welcome from the support sender.

use std::{collections::BTreeSet, future::Future};

use channels::domain::{
    models::{CreateConnectedTeamsChannelRequest, Sender},
    ports::ChannelService,
};
use macro_user_id::user_id::MacroUserIdStr;
use mention_utils::serialize::user_mention;
use messages::domain::models::{
    MessageAttribution, PostMessage, PostMessageNotificationPolicy, SimpleMention,
};
use rootcause::{Report, prelude::ResultExt};
use teams::domain::team_welcome::{NewTeam, TeamWelcome, TeamWelcomeFuture};
use uuid::Uuid;

use crate::service::user::support_channel_welcome::{
    JULIA_EMAIL, SupportChannelMessageGateway, support_user,
};

#[cfg(test)]
mod test;

/// Finds the team a person is on.
pub trait SupportTeamLookup: Send + Sync + 'static {
    /// The team `user` is on, if any.
    fn team_of(
        &self,
        user: &MacroUserIdStr<'_>,
    ) -> impl Future<Output = Result<Option<Uuid>, Report>> + Send;
}

/// Opens a new team's support channel with Macro.
pub struct TeamSupportChannel<C, L, G> {
    channels: C,
    teams: L,
    messages: G,
}

impl<C, L, G> TeamSupportChannel<C, L, G> {
    /// Compose the channel service, the team lookup that finds Macro's team,
    /// and the gateway that posts the welcome.
    pub fn new(channels: C, teams: L, messages: G) -> Self {
        Self {
            channels,
            teams,
            messages,
        }
    }
}

impl<C, L, G> std::fmt::Debug for TeamSupportChannel<C, L, G> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TeamSupportChannel").finish_non_exhaustive()
    }
}

fn support_channel_name(team_name: &str) -> String {
    format!("{team_name} x Macro")
}

fn welcome_message(owner: &MacroUserIdStr<'_>) -> Result<String, Report> {
    Ok(format!(
        "Hey {},\n\
\n\
thanks for creating a team on Macro!\n\
\n\
in addition to your individual support channels, this is your team channel with our engineering, sales and support folks.\n\
\n\
feel free to ask us about pricing plans, submit feature requests here, report bugs, or just tell us what's working and what's confusing as you're getting set up.\n\
\n\
we're happy to help and will quickly iterate on your feedback.",
        user_mention(owner).context("unable to mention the team owner")?,
    ))
}

impl<C, L, G> TeamSupportChannel<C, L, G>
where
    C: ChannelService,
    L: SupportTeamLookup,
    G: SupportChannelMessageGateway,
{
    #[tracing::instrument(
        err,
        skip_all,
        fields(team_id = %team.team_id, channel_id = tracing::field::Empty)
    )]
    async fn open(&self, team: NewTeam) -> Result<(), Report> {
        let julia = support_user(JULIA_EMAIL)?;

        // Macro's team is whichever team the welcome's sender is on, so every
        // environment finds it without configuration.
        let Some(macro_team) = self.teams.team_of(&julia).await? else {
            tracing::warn!(
                "the Macro support sender is on no team; skipping the team support channel"
            );
            return Ok(());
        };
        if macro_team == team.team_id {
            return Ok(());
        }

        let channel = self
            .channels
            .create_connected_teams_channel(
                team.owner.clone(),
                CreateConnectedTeamsChannelRequest {
                    name: support_channel_name(&team.name),
                    team_ids: BTreeSet::from([team.team_id, macro_team]),
                },
            )
            .await
            .context("failed to create the team support channel")?;
        let channel_id =
            Uuid::parse_str(&channel.id).context("team support channel returned an invalid id")?;
        tracing::Span::current().record("channel_id", tracing::field::display(channel_id));

        // The sender is on Macro's team, so the channel already holds them.
        // The owner is the one person told about it; their teammates and
        // Macro's see it in their channel list.
        self.messages
            .post_message(
                Sender::new_from_user(julia),
                channel_id,
                PostMessage {
                    id: None,
                    attribution: MessageAttribution::Unprompted,
                    notification_policy: PostMessageNotificationPolicy::MentionsOnly,
                    content: welcome_message(&team.owner)?,
                    thread_id: None,
                    anchor: None,
                    mentions: vec![SimpleMention::user(&team.owner)],
                    attachments: Vec::new(),
                    nonce: None,
                },
            )
            .await
            .context("failed to post the team support welcome")?;
        Ok(())
    }
}

impl<C, L, G> TeamWelcome for TeamSupportChannel<C, L, G>
where
    C: ChannelService,
    L: SupportTeamLookup,
    G: SupportChannelMessageGateway + 'static,
{
    fn welcome(&self, team: NewTeam) -> TeamWelcomeFuture<'_> {
        Box::pin(self.open(team))
    }
}
