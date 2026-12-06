//! Mail agents expect: `agent_mailbox_expectations`.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;

use super::{PgAgentMailboxError, PgAgentMailboxRepository};
use agent_mailbox_core::expectations::{ExpectedDomain, MailExpectation};

impl PgAgentMailboxRepository {
    /// Holds the agent's mailbox row for the transaction, so two calls at
    /// once never both pass the cap; then clears its closed expectations,
    /// counts its open ones for other domains, and records this one. The row
    /// lock also holds back a mail insert for this agent for the few
    /// milliseconds the transaction takes, which is rare and harmless.
    pub(super) async fn record_expectation(
        &self,
        agent: &MacroUserIdStr<'_>,
        expectation: &MailExpectation,
        max_open: u32,
    ) -> Result<Option<DateTime<Utc>>, PgAgentMailboxError> {
        let mut transaction = self.pool.begin().await?;
        sqlx::query!(
            "SELECT user_id FROM agent_mailboxes WHERE user_id = $1 FOR UPDATE",
            agent.as_ref(),
        )
        .fetch_optional(&mut *transaction)
        .await?;
        sqlx::query!(
            "DELETE FROM agent_mailbox_expectations WHERE user_id = $1 AND until <= now()",
            agent.as_ref(),
        )
        .execute(&mut *transaction)
        .await?;
        let others = sqlx::query_scalar!(
            r#"
            SELECT count(*) AS "count!" FROM agent_mailbox_expectations
            WHERE user_id = $1 AND from_domain <> $2
            "#,
            agent.as_ref(),
            expectation.from_domain.as_str(),
        )
        .fetch_one(&mut *transaction)
        .await?;
        if others >= i64::from(max_open) {
            // Keep the clearing of closed expectations; nothing else changed.
            transaction.commit().await?;
            return Ok(None);
        }
        let until = sqlx::query_scalar!(
            r#"
            INSERT INTO agent_mailbox_expectations (user_id, from_domain, until)
            VALUES ($1, $2, $3)
            ON CONFLICT (user_id, from_domain) DO UPDATE
            SET until = GREATEST(agent_mailbox_expectations.until, EXCLUDED.until)
            RETURNING until
            "#,
            agent.as_ref(),
            expectation.from_domain.as_str(),
            expectation.until,
        )
        .fetch_one(&mut *transaction)
        .await?;
        transaction.commit().await?;
        Ok(Some(until))
    }

    /// The agent's open expectations, by its primary key's prefix.
    pub(super) async fn expectations_open(
        &self,
        agent: &MacroUserIdStr<'_>,
    ) -> Result<Vec<MailExpectation>, PgAgentMailboxError> {
        let rows = sqlx::query!(
            r#"
            SELECT from_domain, until FROM agent_mailbox_expectations
            WHERE user_id = $1 AND until > now()
            "#,
            agent.as_ref(),
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(MailExpectation {
                    from_domain: ExpectedDomain::parse(&row.from_domain)
                        .map_err(|_| PgAgentMailboxError::Corrupt("expected domain"))?,
                    until: row.until,
                })
            })
            .collect()
    }
}
