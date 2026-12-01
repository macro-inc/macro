//! The direct messages a user is in with exactly one other member.

use macro_user_id::user_id::MacroUserIdStr;
use sqlx::PgPool;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// The direct messages `user` is still in whose only other active member is
/// one person, most recently updated first, at most `limit`.
///
/// The user's own active rows are read through the partial
/// `(user_id, channel_id)` index; each direct message among them is then
/// checked by one read of its own active rows. The read is bounded by the
/// user's memberships, never by the table.
pub async fn one_to_one_dms(
    pool: &PgPool,
    user: &MacroUserIdStr<'_>,
    limit: u16,
) -> Result<Vec<Uuid>, sqlx::Error> {
    let mut transaction = pool.begin().await?;
    // A user in a great many channels must not hold a connection long.
    sqlx::query!("SET LOCAL statement_timeout = '5s'")
        .execute(&mut *transaction)
        .await?;
    let channels = sqlx::query_scalar!(
        r#"
        SELECT c.id
        FROM comms_channel_participants mine
        JOIN comms_channels c ON c.id = mine.channel_id
        WHERE mine.user_id = $1
          AND mine.left_at IS NULL
          AND c.channel_type = 'direct_message'
          AND (
              SELECT count(*)
              FROM comms_channel_participants member
              WHERE member.channel_id = c.id AND member.left_at IS NULL
          ) = 2
        ORDER BY c.updated_at DESC, c.id
        LIMIT $2
        "#,
        user.as_ref(),
        i64::from(limit),
    )
    .fetch_all(&mut *transaction)
    .await?;
    transaction.commit().await?;

    Ok(channels)
}
