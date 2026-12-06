//! PostgreSQL reservations and in-process engine calls for verified-address linking.

use email::domain::inbox_entitlement::InboxConnectionFacts;
use email::domain::mailbox::imap_connection::*;
use email::domain::models::{SenderDisplayName, UserProvider};
use imap_engine::domain::{
    inbound::ImapAccounts,
    models::{Binding, ConnectRequest, Discovery, Verification, VerifyRequest},
};
use macro_user_id::user_id::MacroUserIdStr;
use macro_user_id::{
    cowlike::ArcCowStr,
    email::{Email, EmailStr},
};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Clone)]
pub struct PgImapConnections(pub PgPool);

pub(super) fn failure(error: sqlx::Error) -> ImapConnectionError {
    tracing::error!(error=?email::domain::mailbox::DatabaseFailure::from(&error),"IMAP connection persistence failed");
    ImapConnectionError::Unavailable
}

struct ExistingConnection<P = UserProvider> {
    id: Uuid,
    macro_id: String,
    email_address: String,
    provider: Option<P>,
    sync_generation: i64,
    grant_generation: i64,
    disconnect_requested_at: Option<chrono::DateTime<chrono::Utc>>,
    deleting_at: Option<chrono::DateTime<chrono::Utc>>,
}

type ExistingConnectionRow = ExistingConnection<String>;

impl ExistingConnectionRow {
    fn decode(self) -> ExistingConnection {
        ExistingConnection {
            id: self.id,
            macro_id: self.macro_id,
            email_address: self.email_address,
            provider: self.provider.and_then(|provider| provider.parse().ok()),
            sync_generation: self.sync_generation,
            grant_generation: self.grant_generation,
            disconnect_requested_at: self.disconnect_requested_at,
            deleting_at: self.deleting_at,
        }
    }
}

/// Only links the actor owns or can access count: another user's link at the
/// same address is invisible, so a typed address can neither squat nor probe.
/// Returns the address to bind: a reconnect's stored address, else the input.
fn validate_existing_connection(
    existing: Option<&ExistingConnection>,
    actor: &MacroUserIdStr<'_>,
    input: &ImapConnectRequest,
) -> Result<EmailStr<'static>, ImapConnectionError> {
    let Some(existing) = existing else {
        return match input.link_id {
            Some(_) => Err(ImapConnectionError::Changed),
            None => Ok(input.email_address.clone()),
        };
    };
    if existing.provider != Some(UserProvider::Imap) || existing.macro_id != actor.as_ref() {
        return Err(ImapConnectionError::ProviderConflict);
    }
    if existing.disconnect_requested_at.is_some()
        || existing.deleting_at.is_some()
        || input.link_id.is_some_and(|id| id != existing.id)
        || !existing
            .email_address
            .eq_ignore_ascii_case(input.email_address.0.as_ref())
    {
        return Err(ImapConnectionError::Changed);
    }
    EmailStr::try_from(existing.email_address.clone()).map_err(|_| ImapConnectionError::Unavailable)
}

/// A reconnect reads its link by id; a new connection reads the actor's own
/// or delegated links at the address, a conflicting provider first.
async fn existing_connection(
    connection: &mut sqlx::PgConnection,
    actor: &MacroUserIdStr<'_>,
    input: &ImapConnectRequest,
) -> Result<Option<ExistingConnection>, ImapConnectionError> {
    let row = match input.link_id {
        Some(link_id) => sqlx::query_as!(
            ExistingConnectionRow,
            r#"
            SELECT
                l.id,
                l.macro_id,
                l.email_address,
                l.provider::text AS provider,
                l.sync_generation,
                l.grant_generation,
                l.disconnect_requested_at,
                l.deleting_at
            FROM
                email_links l
            WHERE
                l.id = $1
                AND (l.macro_id = $2
                    OR EXISTS (
                        SELECT
                            1
                        FROM
                            macro_user_links u
                        WHERE
                            u.link_id = l.id
                            AND u.primary_macro_id = $2))
            FOR UPDATE OF l
            "#,
            link_id,
            actor.as_ref(),
        )
        .fetch_optional(&mut *connection)
        .await
        .map_err(failure)?,
        None => sqlx::query_as!(
            ExistingConnectionRow,
            r#"
            SELECT
                l.id,
                l.macro_id,
                l.email_address,
                l.provider::text AS provider,
                l.sync_generation,
                l.grant_generation,
                l.disconnect_requested_at,
                l.deleting_at
            FROM
                email_links l
            WHERE
                lower(l.email_address) = lower($1)
                AND (l.macro_id = $2
                    OR EXISTS (
                        SELECT
                            1
                        FROM
                            macro_user_links u
                        WHERE
                            u.link_id = l.id
                            AND u.primary_macro_id = $2))
            ORDER BY
                (l.provider = 'IMAP' AND l.macro_id = $2),
                l.created_at,
                l.id
            LIMIT 1
            FOR UPDATE OF l
            "#,
            input.email_address.0.as_ref(),
            actor.as_ref(),
        )
        .fetch_optional(&mut *connection)
        .await
        .map_err(failure)?,
    };
    Ok(row.map(ExistingConnectionRow::decode))
}

async fn check_new_connection_entitlement(
    connection: &mut sqlx::PgConnection,
    actor: &MacroUserIdStr<'_>,
) -> Result<(), ImapConnectionError> {
    // Count owned and delegated inboxes once, using the actor index for each lane.
    let facts = sqlx::query!(
        r#"
        SELECT
            EXISTS (
                SELECT 1
                FROM "RolesOnUsers" ru
                JOIN "RolesOnPermissions" rp ON rp."roleId" = ru."roleId"
                WHERE ru."userId" = $1
                    AND rp."permissionId" = 'read:professional_features'
            ) AS "professional!",
            (
                SELECT count(*)
                FROM (
                    SELECT id FROM email_links WHERE macro_id=$1
                    UNION
                    SELECT link_id FROM macro_user_links WHERE primary_macro_id=$1
                ) AS inboxes
            ) AS "inboxes!"
        "#,
        actor.as_ref(),
    )
    .fetch_one(connection)
    .await
    .map_err(failure)?;
    if (InboxConnectionFacts {
        professional: facts.professional,
        accessible_inboxes: facts.inboxes,
        reconnecting: false,
    })
    .permits_connection()
    {
        Ok(())
    } else {
        Err(ImapConnectionError::PaymentRequired)
    }
}

impl ImapConnectionRepository for PgImapConnections {
    async fn attempt(
        &self,
        actor: &MacroUserIdStr<'_>,
        request: Uuid,
    ) -> Result<Option<ImapConnectionAttempt>, ImapConnectionError> {
        let row = sqlx::query!(
            r#"
            SELECT
                id,
                user_id,
                credential_owner,
                email,
                link_id,
                verification_id,
                sync_generation,
                grant_generation,
                expected_generation,
                completed
            FROM
                email_imap_connection_attempts
            WHERE
                id = $1
                AND user_id = $2
            "#,
            request,
            actor.as_ref(),
        )
        .fetch_optional(&self.0)
        .await
        .map_err(failure)?;
        if row.as_ref().is_some_and(|row| row.completed) {
            let current = sqlx::query_scalar!(
                r#"
                SELECT
                    EXISTS (
                        SELECT
                            1
                        FROM
                            email_links l
                            JOIN email_imap_connection_attempts a ON a.link_id = l.id
                        WHERE
                            a.id = $1
                            AND l.macro_id = $2
                            AND l.is_sync_active
                            AND l.sync_generation = a.sync_generation
                            AND l.grant_generation = a.grant_generation) AS "current!"
                "#,
                request,
                actor.as_ref(),
            )
            .fetch_one(&self.0)
            .await
            .map_err(failure)?;
            if !current {
                return Err(ImapConnectionError::Changed);
            }
        }
        row.map(|row| {
            Ok(ImapConnectionAttempt {
                id: row.id,
                owner: MacroUserIdStr::try_from(row.user_id)
                    .map_err(|_| ImapConnectionError::Unavailable)?,
                credential_owner: row.credential_owner,
                email: EmailStr::try_from(row.email)
                    .map_err(|_| ImapConnectionError::Unavailable)?,
                verification_id: row.verification_id,
                binding: Binding {
                    link_id: row.link_id,
                    sync_generation: imap_engine::domain::models::SyncGeneration::new(
                        row.sync_generation,
                    ),
                    grant_generation: imap_engine::domain::models::GrantGeneration::new(
                        row.grant_generation,
                    ),
                },
                expected_generation: row.expected_generation,
                completed: row.completed,
            })
        })
        .transpose()
    }

    async fn preflight(
        &self,
        actor: &MacroUserIdStr<'_>,
        input: &ImapConnectRequest,
    ) -> Result<EmailStr<'static>, ImapConnectionError> {
        let mut tx = self.0.begin().await.map_err(failure)?;
        sqlx::query!(
            r#"
            SET LOCAL statement_timeout = '15s'
            "#,
        )
        .execute(&mut *tx)
        .await
        .map_err(failure)?;
        let existing = existing_connection(&mut tx, actor, input).await?;
        let email = validate_existing_connection(existing.as_ref(), actor, input)?;
        if existing.is_none() {
            check_new_connection_entitlement(&mut tx, actor).await?;
        }
        tx.commit().await.map_err(failure)?;
        Ok(email)
    }

    async fn reserve(
        &self,
        actor: &MacroUserIdStr<'_>,
        credential_owner: &str,
        input: &ImapConnectRequest,
        email: &EmailStr<'static>,
        verification: &Verification,
    ) -> Result<ImapConnectionAttempt, ImapConnectionError> {
        let mut tx = self.0.begin().await.map_err(failure)?;
        sqlx::query!(
            r#"
            SET LOCAL statement_timeout = '15s'
            "#,
        )
        .execute(&mut *tx)
        .await
        .map_err(failure)?;
        sqlx::query!(
            r#"
            SELECT
                1 AS locked
            FROM
                pg_advisory_xact_lock(hashtextextended($1, 0))
            "#,
            format!("inbox-entitlement:{actor}"),
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(failure)?;
        // Gmail and Outlook initialization use this same address lock.
        sqlx::query!(
            r#"
            SELECT
                1 AS locked
            FROM
                pg_advisory_xact_lock(hashtextextended($1, 0))
            "#,
            email.0.as_ref().to_ascii_lowercase(),
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(failure)?;
        let existing = existing_connection(&mut tx, actor, input).await?;
        // The verification was made for the preflight's address; a link
        // re-addressed since then cannot take it.
        if validate_existing_connection(existing.as_ref(), actor, input)?
            .0
            .as_ref()
            != email.0.as_ref()
        {
            return Err(ImapConnectionError::Changed);
        }
        if existing.is_none() {
            check_new_connection_entitlement(&mut tx, actor).await?;
        }
        let (link, expected, sync, grant) = match existing {
            Some(existing) => (
                existing.id,
                Some(existing.sync_generation),
                existing.sync_generation + 1,
                existing.grant_generation + 1,
            ),
            None => (macro_uuid::generate_uuid_v7(), None, 1, 1),
        };
        if expected.is_none() {
            // A provisional link is inactive and always has a durable attempt.
            // It is promoted by recovery if the caller loses the HTTP response.
            sqlx::query!(
                r#"
                INSERT INTO email_links (id, macro_id, fusionauth_user_id, email_address, provider, is_sync_active, sync_generation, grant_generation)
                    VALUES ($1, $2, $3, $4, 'IMAP', false, $5, $6)
                "#,
                link,
                actor.as_ref(),
                credential_owner,
                email.0.as_ref(),
                sync,
                grant,
            ).execute(&mut *tx).await.map_err(failure)?;
            sqlx::query!(
                r#"
                INSERT INTO email_settings (link_id)
                    VALUES ($1)
                ON CONFLICT (link_id)
                    DO NOTHING
                "#,
                link,
            )
            .execute(&mut *tx)
            .await
            .map_err(failure)?;
        }
        let pending = sqlx::query_scalar!(
            r#"
            SELECT
                id
            FROM
                email_imap_connection_attempts
            WHERE
                link_id = $1
                AND NOT completed
            "#,
            link,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(failure)?;
        if pending.is_some_and(|id| id != input.request_id) {
            return Err(ImapConnectionError::Changed);
        }
        let inserted = sqlx::query!(
            r#"
            INSERT INTO email_imap_connection_attempts (id, user_id, credential_owner, email, link_id, verification_id, expected_generation, sync_generation, grant_generation, sender_name)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
            ON CONFLICT (id)
                DO NOTHING
            "#,
            input.request_id,
            actor.as_ref(),
            credential_owner,
            email.0.as_ref(),
            link,
            verification.id,
            expected,
            sync,
            grant,
            input.display_name.as_ref().map(SenderDisplayName::as_str),
        ).execute(&mut *tx).await.map_err(failure)?;
        if inserted.rows_affected() == 0 {
            // The global request ID can belong to an unrelated reservation.
            // A provisional link created above must roll back with this one.
            tx.rollback().await.map_err(failure)?;
            return self
                .attempt(actor, input.request_id)
                .await?
                .filter(|attempt| attempt.binding.link_id == link)
                .ok_or(ImapConnectionError::Changed);
        }
        tx.commit().await.map_err(failure)?;
        self.attempt(actor, input.request_id)
            .await?
            .ok_or(ImapConnectionError::Changed)
    }

    async fn lease(
        &self,
        attempt: &ImapConnectionAttempt,
    ) -> Result<ImapConnectionLease, ImapConnectionError> {
        recovery::lease(self, attempt).await
    }

    async fn claim_pending(&self) -> Result<Option<ImapConnectionLease>, ImapConnectionError> {
        recovery::claim_pending(self).await
    }

    async fn defer(
        &self,
        lease: &ImapConnectionLease,
        delay: chrono::Duration,
    ) -> Result<(), ImapConnectionError> {
        recovery::defer(self, lease, delay).await
    }

    #[tracing::instrument(skip_all, name = "email.imap.connection.activate", fields(
        mailbox.link_id = %lease.attempt.binding.link_id,
        sync.provider_retry_at = tracing::field::Empty,
    ))]
    async fn activate(&self, lease: &ImapConnectionLease) -> Result<Uuid, ImapConnectionError> {
        let attempt = &lease.attempt;
        let mut tx = self.0.begin().await.map_err(failure)?;
        sqlx::query!(
            r#"
            SET LOCAL statement_timeout = '15s'
            "#,
        )
        .execute(&mut *tx)
        .await
        .map_err(failure)?;
        sqlx::query!(
            r#"
            SELECT
                1 AS locked
            FROM
                pg_advisory_xact_lock(hashtextextended($1, 0))
            "#,
            attempt.email.0.as_ref().to_ascii_lowercase(),
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(failure)?;
        let receipt = sqlx::query!(
            r#"
            SELECT
                completed
            FROM
                email_imap_connection_attempts
            WHERE
                id = $1
                AND user_id = $2
                AND link_id = $3
                AND (completed OR (lease_id = $4 AND lease_until > now()))
            FOR UPDATE
            "#,
            attempt.id,
            attempt.owner.as_ref(),
            attempt.binding.link_id,
            lease.nonce,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(failure)?
        .ok_or(ImapConnectionError::Changed)?;
        if receipt.completed {
            return Ok(attempt.binding.link_id);
        }
        let current = sqlx::query!(
            r#"
            SELECT
                id,
                macro_id,
                email_address,
                provider::text AS provider,
                sync_generation
            FROM
                email_links
            WHERE
                id = $1
            FOR UPDATE
            "#,
            attempt.binding.link_id,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(failure)?;
        let Some(current) = current else {
            return Err(ImapConnectionError::Changed);
        };
        let expected = attempt
            .expected_generation
            .unwrap_or(attempt.binding.sync_generation.get());
        let provider = current.provider.and_then(|provider| provider.parse().ok());
        if current.id != attempt.binding.link_id
            || current.macro_id != attempt.owner.as_ref()
            || !current
                .email_address
                .eq_ignore_ascii_case(attempt.email.0.as_ref())
            || provider != Some(UserProvider::Imap)
            || current.sync_generation != expected
        {
            return Err(ImapConnectionError::Changed);
        }
        // A changed password does not cancel an already persisted provider wait.
        let provider_retry_at = sqlx::query_scalar!(
            r#"
            SELECT
                max(provider_retry_at)
            FROM
                email_sync_streams
            WHERE
                link_id = $1
                AND generation = $2
                AND provider = 'IMAP'
                AND provider_retry_at > now()
            "#,
            attempt.binding.link_id,
            expected,
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(failure)?;
        if let Some(until) = provider_retry_at {
            tracing::Span::current().record("sync.provider_retry_at", until.timestamp_millis());
        }
        sqlx::query!(
            r#"
            UPDATE
                email_links
            SET
                is_sync_active = true,
                needs_reauth = false,
                sync_generation = $2,
                grant_generation = $3,
                last_sync_error_at = NULL,
                updated_at = now()
            WHERE
                id = $1
            "#,
            attempt.binding.link_id,
            attempt.binding.sync_generation.get(),
            attempt.binding.grant_generation.get(),
        )
        .execute(&mut *tx)
        .await
        .map_err(failure)?;
        // A name given while connecting replaces the saved one; none keeps it.
        sqlx::query!(
            r#"
            INSERT INTO email_imap_link_state (link_id, sender_name)
            SELECT
                link_id,
                sender_name
            FROM
                email_imap_connection_attempts
            WHERE
                id = $2
                AND link_id = $1
                AND sender_name IS NOT NULL
            ON CONFLICT (link_id)
                DO UPDATE SET
                    sender_name = EXCLUDED.sender_name
            "#,
            attempt.binding.link_id,
            attempt.id,
        )
        .execute(&mut *tx)
        .await
        .map_err(failure)?;
        // A reconnect starts with no reported mailbox issue or unreadable messages.
        sqlx::query!(
            r#"
            UPDATE
                email_imap_link_state
            SET
                mailbox_issue = NULL,
                unreadable_messages = 0
            WHERE
                link_id = $1
            "#,
            attempt.binding.link_id,
        )
        .execute(&mut *tx)
        .await
        .map_err(failure)?;
        email::outbound::mailbox_pg::parked_work_recovery::unpark_link_page(
            &mut tx,
            attempt.binding.link_id,
            64,
        )
        .await
        .map_err(failure)?;
        // Rebind unresolved intents. A command first reads live organization
        // under the new binding and confirms any target already at its desired state.
        sqlx::query!(
            r#"
            UPDATE
                email_mailbox_commands
            SET
                generation = $2,
                status = 'pending',
                lease_id = NULL,
                lease_until = NULL
            WHERE
                link_id = $1
                AND generation = $3
                AND status IN ('pending', 'running', 'confirming')
            "#,
            attempt.binding.link_id,
            attempt.binding.sync_generation.get(),
            attempt
                .expected_generation
                .unwrap_or(attempt.binding.sync_generation.get()),
        )
        .execute(&mut *tx)
        .await
        .map_err(failure)?;
        sqlx::query!(
            r#"
            UPDATE
                email_mailbox_drafts
            SET
                generation = $2,
                lease_id = NULL,
                lease_until = NULL
            WHERE
                link_id = $1
                AND state NOT IN ('sent', 'deleted')
            "#,
            attempt.binding.link_id,
            attempt.binding.sync_generation.get(),
        )
        .execute(&mut *tx)
        .await
        .map_err(failure)?;
        sqlx::query!(
            r#"
            INSERT INTO email_sync_streams (
                id, link_id, generation, kind, scope_id, provider_retry_at, next_run_at
            )
            VALUES ($1, $2, $3, 'folder_catalog', 'mail', $4, GREATEST(now(), $4))
            ON CONFLICT
                DO NOTHING
            "#,
            macro_uuid::generate_uuid_v7(),
            attempt.binding.link_id,
            attempt.binding.sync_generation.get(),
            provider_retry_at,
        )
        .execute(&mut *tx)
        .await
        .map_err(failure)?;
        sqlx::query!(
            r#"
            UPDATE
                email_imap_connection_attempts
            SET
                completed = true,
                lease_id = NULL,
                lease_until = NULL,
                updated_at = now()
            WHERE
                id = $1
            "#,
            attempt.id,
        )
        .execute(&mut *tx)
        .await
        .map_err(failure)?;
        tx.commit().await.map_err(failure)?;
        email::outbound::mailbox_pg::parked_work_recovery::resume_link(
            &self.0,
            attempt.binding.link_id,
        )
        .await;
        Ok(attempt.binding.link_id)
    }

    async fn abandon(&self, lease: &ImapConnectionLease) -> Result<(), ImapConnectionError> {
        let attempt = &lease.attempt;
        let mut tx = self.0.begin().await.map_err(failure)?;
        sqlx::query!(
            r#"
            SET LOCAL statement_timeout = '15s'
            "#,
        )
        .execute(&mut *tx)
        .await
        .map_err(failure)?;
        // Remove the fenced reservation first. A stale worker must never delete
        // the provisional link owned by a newer lease or a completed promotion.
        let removed = sqlx::query_scalar!(
            r#"
            WITH locked AS MATERIALIZED (
                SELECT id, completed, lease_id, lease_until
                FROM email_imap_connection_attempts
                WHERE id = $1 AND user_id = $2
                FOR UPDATE
            )
            DELETE FROM email_imap_connection_attempts a
            USING locked
            WHERE a.id = $1 AND a.id = locked.id
                AND NOT locked.completed
                AND locked.lease_id = $3
                AND locked.lease_until > now()
            RETURNING a.id
            "#,
            attempt.id,
            attempt.owner.as_ref(),
            lease.nonce,
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(failure)?;
        if removed.is_none() {
            return Err(ImapConnectionError::Changed);
        }
        if attempt.expected_generation.is_none() {
            sqlx::query!(
                r#"
                DELETE FROM email_links
                WHERE id = $1
                    AND macro_id = $2
                    AND NOT is_sync_active
                    AND sync_generation = $3
                    AND disconnect_requested_at IS NULL
                "#,
                attempt.binding.link_id,
                attempt.owner.as_ref(),
                attempt.binding.sync_generation.get(),
            )
            .execute(&mut *tx)
            .await
            .map_err(failure)?;
        }
        tx.commit().await.map_err(failure)
    }

    async fn owned_address_is_connected(
        &self,
        actor: &MacroUserIdStr<'_>,
    ) -> Result<bool, ImapConnectionError> {
        sqlx::query_scalar!(
            r#"
            SELECT
                EXISTS (
                    SELECT
                        1
                    FROM
                        email_links l
                    WHERE
                        lower(email_address) = lower($2)
                        AND (l.macro_id = $1
                            OR EXISTS (
                                SELECT
                                    1
                                FROM
                                    macro_user_links u
                                WHERE
                                    u.link_id = l.id
                                    AND u.primary_macro_id = $1))) AS "connected!"
            "#,
            actor.as_ref(),
            actor.email_str(),
        )
        .fetch_one(&self.0)
        .await
        .map_err(failure)
    }
}
#[derive(Clone)]
pub struct ImapConnectionClient {
    pub(super) accounts: std::sync::Arc<dyn ImapAccounts>,
    hints: std::sync::Arc<dyn imap_engine::domain::inbound::ImapProviderHints>,
}
impl ImapConnectionClient {
    pub fn new(
        accounts: std::sync::Arc<dyn ImapAccounts>,
        hints: std::sync::Arc<dyn imap_engine::domain::inbound::ImapProviderHints>,
    ) -> Self {
        Self { accounts, hints }
    }
}
impl ImapConnectionGateway for ImapConnectionClient {
    async fn provider_hint(
        &self,
        email: &Email<ArcCowStr<'_>>,
    ) -> Result<Discovery, ImapConnectionError> {
        Ok(self.hints.lookup(email).await?)
    }
    async fn discover(
        &self,
        actor: &MacroUserIdStr<'_>,
        email: &Email<ArcCowStr<'_>>,
    ) -> Result<Discovery, ImapConnectionError> {
        Ok(self.accounts.discover(actor.as_ref(), email).await?)
    }
    async fn verify(&self, input: &VerifyRequest) -> Result<Verification, ImapConnectionError> {
        Ok(self.accounts.verify(input.clone()).await?)
    }
    async fn connect(
        &self,
        link: Uuid,
        input: &ConnectRequest,
    ) -> Result<Binding, ImapConnectionError> {
        Ok(self.accounts.connect(link, input.clone()).await?)
    }
}

#[derive(Clone)]
pub struct ImapEnrollment(pub Option<feature_flags::outbound::posthog::PostHogFeatureFlags>);
impl ImapConnectionEnrollment for ImapEnrollment {
    async fn enabled(&self, actor: &MacroUserIdStr<'_>) -> bool {
        use feature_flags::FeatureFlags;
        let Some(flags) = &self.0 else { return false };
        flags
            .load(actor)
            .await
            .inspect_err(|_| {
                tracing::warn!(
                    feature_flag = models_email::service::link::IMAP_CONNECTIONS_FLAG,
                    "IMAP enrollment flag unavailable; new connections remain disabled"
                );
            })
            .map(|snapshot| snapshot.is_enabled(models_email::service::link::IMAP_CONNECTIONS_FLAG))
            .unwrap_or(false)
    }
}

mod recovery;

#[cfg(test)]
mod test;
