//! Channels shared by several teams. The system creates one for an owner on
//! one of the teams; from then on each team's roster decides who is in it
//! (`ChannelRepo::auto_join_by_team_id`, `ChannelRepo::leave_by_team_id`).

use super::ChannelServiceImpl;
use crate::domain::{
    events::ChannelEvent,
    models::{ChannelType, CreateChannelResponse, CreateConnectedTeamsChannelRequest, Sender},
    ports::{ChannelEventDispatcher, ChannelMutationErr, ChannelRepo},
};
use macro_user_id::user_id::MacroUserIdStr;

/// Fewest teams a connected channel joins; one team is a team channel.
const MIN_CONNECTED_TEAMS: usize = 2;

impl<R, E, P, F> ChannelServiceImpl<R, E, P, F>
where
    R: ChannelRepo,
    E: ChannelEventDispatcher,
{
    /// Create a private channel shared by `req.team_ids`, owned by `owner`
    /// and created by the Macro system bot on their behalf.
    #[tracing::instrument(
        err,
        skip_all,
        fields(team_count = req.team_ids.len(), channel_id = tracing::field::Empty)
    )]
    pub(super) async fn create_connected_teams_channel_record(
        &self,
        owner: MacroUserIdStr<'static>,
        req: CreateConnectedTeamsChannelRequest,
    ) -> Result<CreateChannelResponse, ChannelMutationErr> {
        let name = req.name.trim().to_owned();
        if name.is_empty() {
            return Err(ChannelMutationErr::BadRequest(
                "a connected teams channel needs a name".to_string(),
            ));
        }
        if req.team_ids.len() < MIN_CONNECTED_TEAMS {
            return Err(ChannelMutationErr::BadRequest(
                "a connected teams channel needs at least two teams".to_string(),
            ));
        }

        // The owner keeps the channel through their own team: an owner on
        // none of the teams would hold a channel no roster explains.
        let owner_team = self
            .repo
            .get_user_team_id(&owner)
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        if !owner_team.is_some_and(|team_id| req.team_ids.contains(&team_id)) {
            return Err(ChannelMutationErr::Unauthorized(
                "the owner must be on one of the connected teams".to_string(),
            ));
        }

        let created = self
            .repo
            .create_connected_teams_channel(
                owner.clone(),
                CreateConnectedTeamsChannelRequest {
                    name: name.clone(),
                    team_ids: req.team_ids,
                },
            )
            .await
            .map_err(|e| ChannelMutationErr::Repo(e.into()))?;
        tracing::Span::current().record("channel_id", tracing::field::display(created.id));

        self.events.dispatch(ChannelEvent::ChannelCreated {
            channel_id: created.id,
            actor: Sender::new_from_bot(bot_id::MACRO_SYSTEM_BOT_ID),
            on_behalf_of: Some(owner),
            channel_type: ChannelType::Private,
            channel_name: Some(name),
            participant_user_ids: created.participant_user_ids,
        });

        Ok(CreateChannelResponse {
            id: created.id.to_string(),
        })
    }
}
