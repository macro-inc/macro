//! Where an agent may ask for a credential: current channel participants,
//! read fresh from the channel's participant rows on every ask, and the team
//! a team channel belongs to.
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use passwords::domain::{
    agent::ports::AgentChannels,
    models::{Error, TeamId},
};
use sqlx::PgPool;
use uuid::Uuid;

/// Current participants, from `comms_channel_participants`.
pub struct PgAgentChannels {
    pub pool: PgPool,
}

#[async_trait::async_trait]
impl AgentChannels for PgAgentChannels {
    #[tracing::instrument(name = "passwords.agent.channel_participants", skip_all, fields(channel_id = %channel, user_count = users.len()), err)]
    async fn participants(
        &self,
        channel: Uuid,
        users: &[MacroUserIdStr<'static>],
    ) -> Result<Vec<MacroUserIdStr<'static>>, Error> {
        let users: Vec<String> = users.iter().map(ToString::to_string).collect();
        let present = sqlx::query_scalar!(
            "SELECT user_id FROM comms_channel_participants WHERE channel_id=$1 AND user_id=ANY($2) AND left_at IS NULL",
            channel,
            &users
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|_| Error::Unavailable)?;
        present
            .into_iter()
            .map(|user| {
                MacroUserIdStr::parse_from_str(&user)
                    .map(CowLike::into_owned)
                    .map_err(|_| Error::Unavailable)
            })
            .collect()
    }

    #[tracing::instrument(name = "passwords.agent.channel_team", skip_all, fields(channel_id = %channel), err)]
    async fn team(&self, channel: Uuid) -> Result<Option<TeamId>, Error> {
        let team = sqlx::query_scalar!("SELECT team_id FROM comms_channels WHERE id=$1", channel)
            .fetch_optional(&self.pool)
            .await
            .map_err(|_| Error::Unavailable)?
            .flatten();
        Ok(team.map(TeamId))
    }
}
