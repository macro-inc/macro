//! Agents' mailbox addresses, read in one query for a page of names.

use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;

use super::{PgAgentMailboxError, PgAgentMailboxRepository};
use agent_mailbox_core::models::MailboxAddress;
use agent_mailbox_core::ports::MailboxAddresses;

impl MailboxAddresses for PgAgentMailboxRepository {
    type Err = PgAgentMailboxError;

    #[tracing::instrument(
        name = "agent_mailbox.ready_addresses",
        skip_all,
        fields(agent_count = agents.len()),
        err
    )]
    async fn ready_addresses(
        &self,
        agents: &[MacroUserIdStr<'_>],
    ) -> Result<Vec<MailboxAddress>, Self::Err> {
        if agents.is_empty() {
            return Ok(Vec::new());
        }

        let ids: Vec<&str> = agents.iter().map(|agent| agent.as_ref()).collect();

        // One primary-key probe per agent.
        let rows = sqlx::query!(
            r#"
            SELECT user_id, address AS "address!"
            FROM agent_mailboxes
            WHERE user_id = ANY($1::text[])
              AND ready
              AND address IS NOT NULL
            "#,
            &ids as &[&str],
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter()
            .map(|row| {
                let agent = MacroUserIdStr::parse_from_str(&row.user_id)
                    .map_err(|_| PgAgentMailboxError::CorruptUserId)?
                    .into_owned();
                Ok(MailboxAddress {
                    agent,
                    address: row.address,
                })
            })
            .collect()
    }
}
