//! Raw channel writers for seed data and tests. They skip the channel
//! service's policy and side effects; product code creates channels through
//! `channels_core::service`.

use channel_types::{ChannelType, ParticipantRole};
use rootcause::prelude::ResultExt as _;
use sqlx::PgPool;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// A channel to write, with its owner and members.
#[derive(Debug)]
pub struct SeedChannelOptions {
    /// The channel id; `None` generates one.
    pub channel_id: Option<Uuid>,
    /// Optional channel name.
    pub name: Option<String>,
    /// The user ID of the channel owner.
    pub owner_id: String,
    /// Optional organization ID.
    pub org_id: Option<i64>,
    /// The type of channel.
    pub channel_type: ChannelType,
    /// Participant user IDs. The owner is added as owner whether listed or not.
    pub participants: Vec<String>,
    /// Backing team ID. Required for team channels, null otherwise.
    pub team_id: Option<Uuid>,
}

/// Write a channel, its owner and members, and the owner's activity row in one
/// transaction. Returns the channel id.
#[tracing::instrument(
    skip_all,
    fields(channel_type = ?options.channel_type, participants = options.participants.len())
)]
pub async fn seed_channel(
    pool: &PgPool,
    options: SeedChannelOptions,
) -> Result<Uuid, rootcause::Report> {
    let channel_id = options
        .channel_id
        .unwrap_or_else(macro_uuid::generate_uuid_v7);
    let mut transaction = pool.begin().await.context("unable to begin transaction")?;

    let channel_id = sqlx::query_scalar!(
        r#"
        INSERT INTO comms_channels (id, name, owner_id, org_id, team_id, channel_type)
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id
        "#,
        channel_id,
        options.name,
        options.owner_id,
        options.org_id,
        options.team_id,
        options.channel_type as ChannelType
    )
    .fetch_one(&mut *transaction)
    .await
    .context("unable to create channel")?;

    sqlx::query!(
        r#"
        INSERT INTO comms_channel_participants (channel_id, role, user_id)
        VALUES ($1, $2, $3)
        "#,
        channel_id,
        ParticipantRole::Owner as ParticipantRole,
        options.owner_id
    )
    .execute(&mut *transaction)
    .await
    .context("unable to create channel participant for owner")?;

    for participant in options
        .participants
        .iter()
        .filter(|p| *p != &options.owner_id)
    {
        sqlx::query!(
            r#"
            INSERT INTO comms_channel_participants (channel_id, role, user_id)
            VALUES ($1, $2, $3)
            "#,
            channel_id,
            ParticipantRole::Member as ParticipantRole,
            participant
        )
        .execute(&mut *transaction)
        .await
        .context("unable to create channel participant")?;
    }

    sqlx::query!(
        r#"
        INSERT INTO comms_activity (id, user_id, channel_id, created_at, updated_at)
        VALUES ($1, $2, $3, NOW(), NOW())
        "#,
        macro_uuid::generate_uuid_v7(),
        options.owner_id,
        channel_id,
    )
    .execute(&mut *transaction)
    .await
    .context("unable to create activity for channel")?;

    transaction
        .commit()
        .await
        .context("unable to commit transaction")?;

    Ok(channel_id)
}
