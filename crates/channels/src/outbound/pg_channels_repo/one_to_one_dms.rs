//! The direct messages a user is in with exactly one other member.

use macro_user_id::user_id::MacroUserIdStr;
use uuid::Uuid;

use super::PgChannelsRepo;
use crate::domain::dm::OneToOneDms;

#[cfg(test)]
mod test;

impl OneToOneDms for PgChannelsRepo {
    type Err = sqlx::Error;

    /// The user's own active rows are read through the partial
    /// `(user_id, channel_id)` index; each direct message among them is then
    /// checked through the `(channel_id, user_id)` active index for one
    /// other member and no second one, reading at most two rows. The read
    /// grows with the user's memberships, never with the table.
    #[tracing::instrument(skip_all, fields(limit), err)]
    async fn one_to_one_dms(
        &self,
        user: &MacroUserIdStr<'_>,
        limit: u16,
    ) -> Result<Vec<Uuid>, sqlx::Error> {
        let mut transaction = self.pool.begin().await?;
        // The cost follows the user's memberships, which have no bound: a
        // user in a great many channels must not hold a connection long.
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
              AND EXISTS (
                  SELECT 1 FROM comms_channel_participants other
                  WHERE other.channel_id = c.id AND other.left_at IS NULL AND other.user_id <> $1
              )
              AND NOT EXISTS (
                  SELECT 1 FROM comms_channel_participants other
                  WHERE other.channel_id = c.id AND other.left_at IS NULL AND other.user_id <> $1
                  OFFSET 1
              )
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
}
