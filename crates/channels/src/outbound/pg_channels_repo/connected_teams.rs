//! Channels shared by several teams (`comms_channel_connected_teams`): their
//! creation, and the joins and leaves that follow each team's roster.

use anyhow::Context;
use macro_user_id::user_id::MacroUserIdStr;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::{PgChannelsRepo, create_activity};
use crate::domain::models::{
    ChannelType, CreateConnectedTeamsChannelRequest, CreatedChannel, ParticipantRole,
};

#[cfg(test)]
mod test;

impl PgChannelsRepo {
    /// Insert a private channel, its connected teams, the owner and every
    /// current member of those teams, in one transaction.
    pub(super) async fn insert_connected_teams_channel(
        &self,
        owner_id: MacroUserIdStr<'_>,
        req: CreateConnectedTeamsChannelRequest,
    ) -> anyhow::Result<CreatedChannel> {
        let CreateConnectedTeamsChannelRequest { name, team_ids } = req;
        let team_ids: Vec<Uuid> = team_ids.into_iter().collect();
        let channel_id = macro_uuid::generate_uuid_v7();
        let mut transaction = self.pool.begin().await?;

        // A join adds its `team_user` row and only later reads the team's
        // connected channels, so a creation could read the roster before
        // the join commits while the join reads the links before the
        // creation commits, and miss the member. Locking the teams FOR
        // UPDATE conflicts with the key-share lock the `team_user` insert
        // takes on its team: a join in flight finishes before the roster
        // read below, and a later one waits until this channel is
        // committed. `leave_by_team_id` takes a share lock for the same
        // reason. Ids are locked in order so two creations cannot deadlock.
        sqlx::query!(
            "SELECT id FROM team WHERE id = ANY($1) ORDER BY id FOR UPDATE",
            &team_ids,
        )
        .fetch_all(&mut *transaction)
        .await
        .context("unable to lock connected teams")?;

        // The service checked the owner's team before this transaction; a
        // removal committed since would already have run its channel leaves,
        // so the owner would keep a channel no roster explains. With the
        // teams locked, no removal can land between this check and commit.
        let owner_on_team = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM team_user WHERE user_id = $1 AND team_id = ANY($2)
            ) AS "on_team!"
            "#,
            owner_id.as_ref(),
            &team_ids,
        )
        .fetch_one(&mut *transaction)
        .await
        .context("unable to check the owner's team")?;
        if !owner_on_team {
            anyhow::bail!("the owner is no longer on any of the connected teams");
        }

        sqlx::query!(
            r#"
            INSERT INTO comms_channels (id, name, owner_id, channel_type)
            VALUES ($1, $2, $3, $4)
            "#,
            channel_id,
            name,
            owner_id.as_ref(),
            ChannelType::Private as ChannelType,
        )
        .execute(&mut *transaction)
        .await
        .context("unable to create connected teams channel")?;

        sqlx::query!(
            r#"
            INSERT INTO comms_channel_connected_teams (channel_id, team_id)
            SELECT $1, team_id
            FROM UNNEST($2::uuid[]) AS team_id
            "#,
            channel_id,
            &team_ids,
        )
        .execute(&mut *transaction)
        .await
        .context("unable to connect teams to channel")?;

        sqlx::query!(
            r#"
            INSERT INTO comms_channel_participants (channel_id, role, user_id)
            VALUES ($1, $2, $3)
            "#,
            channel_id,
            ParticipantRole::Owner as ParticipantRole,
            owner_id.as_ref(),
        )
        .execute(&mut *transaction)
        .await
        .context("unable to add connected teams channel owner")?;

        // `team_user_team_id_idx` reads each team's roster; the owner is on
        // one of them and keeps their owner row.
        sqlx::query!(
            r#"
            INSERT INTO comms_channel_participants (channel_id, role, user_id)
            SELECT $1, 'member'::comms_participant_role, user_id
            FROM team_user
            WHERE team_id = ANY($2)
            ON CONFLICT (channel_id, user_id) DO NOTHING
            "#,
            channel_id,
            &team_ids,
        )
        .execute(&mut *transaction)
        .await
        .context("unable to add connected team members to channel")?;

        let participant_user_ids = sqlx::query_scalar!(
            r#"
            SELECT user_id
            FROM comms_channel_participants
            WHERE channel_id = $1 AND left_at IS NULL
            ORDER BY user_id
            "#,
            channel_id,
        )
        .fetch_all(&mut *transaction)
        .await
        .context("unable to fetch connected teams channel participants")?
        .into_iter()
        .map(MacroUserIdStr::try_from)
        .collect::<Result<Vec<_>, _>>()
        .context("connected teams channel contains an invalid user id")?;

        create_activity(&mut *transaction, channel_id, owner_id.as_ref())
            .await
            .context("unable to create activity for channel")?;

        transaction
            .commit()
            .await
            .context("unable to commit connected teams channel")?;
        Ok(CreatedChannel {
            id: channel_id,
            participant_user_ids,
        })
    }

    /// Whether `channel_id` is connected to teams.
    pub(super) async fn has_connected_teams(&self, channel_id: Uuid) -> anyhow::Result<bool> {
        let connected = sqlx::query_scalar!(
            r#"
            SELECT EXISTS (
                SELECT 1 FROM comms_channel_connected_teams WHERE channel_id = $1
            ) AS "connected!"
            "#,
            channel_id,
        )
        .fetch_one(&self.pool)
        .await
        .context("unable to read the channel's connected teams")?;
        Ok(connected)
    }
}

/// Add or reactivate `user_id` in every channel `team_id` is connected to.
/// A member who left such a channel comes back, as with team channels, with
/// the role they had: the owner leaving their team and rejoining stays owner.
pub(super) async fn join_connected_channels(
    transaction: &mut Transaction<'_, Postgres>,
    team_id: &Uuid,
    user_id: &MacroUserIdStr<'_>,
) -> anyhow::Result<Vec<Uuid>> {
    sqlx::query_scalar!(
        r#"
        INSERT INTO comms_channel_participants (channel_id, user_id, role)
        SELECT channel_id, $2, 'member'::comms_participant_role
        FROM comms_channel_connected_teams
        WHERE team_id = $1
        ON CONFLICT (channel_id, user_id) DO UPDATE
        SET joined_at = NOW(),
            left_at = NULL
        WHERE comms_channel_participants.left_at IS NOT NULL
        RETURNING channel_id
        "#,
        team_id,
        user_id.as_ref(),
    )
    .fetch_all(&mut **transaction)
    .await
    .context("unable to auto-join connected team channels")
}

/// Soft-leave `user_id` from every channel `team_id` is connected to.
pub(super) async fn leave_connected_channels(
    transaction: &mut Transaction<'_, Postgres>,
    team_id: &Uuid,
    user_id: &MacroUserIdStr<'_>,
) -> anyhow::Result<Vec<Uuid>> {
    // Wait out a connected channel being created for this team: it read the
    // roster before the leave, so the links below must include it.
    sqlx::query!("SELECT id FROM team WHERE id = $1 FOR SHARE", team_id)
        .fetch_optional(&mut **transaction)
        .await
        .context("unable to lock the team for its channel leaves")?;
    sqlx::query_scalar!(
        r#"
        UPDATE comms_channel_participants AS cp
        SET left_at = NOW()
        FROM comms_channel_connected_teams AS ct
        WHERE cp.channel_id = ct.channel_id
          AND ct.team_id = $1
          AND cp.user_id = $2
          AND cp.left_at IS NULL
        RETURNING cp.channel_id
        "#,
        team_id,
        user_id.as_ref(),
    )
    .fetch_all(&mut **transaction)
    .await
    .context("unable to leave connected team channels")
}
