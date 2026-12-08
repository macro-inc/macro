//! Queries for recognising and recovering a stranded `macro_user` left behind
//! by a timed-out `user.create` webhook or a half-finished account deletion.

#[cfg(test)]
mod test;

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

/// Existing account facts for an email address during `user.create`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistingSignupAccount {
    /// Existing `macro_user.id` (FusionAuth user id).
    pub macro_user_id: Uuid,
    /// Primary email stored on `macro_user`.
    pub account_email: String,
    /// Legacy account billing key stored on `macro_user`.
    pub account_stripe_customer_id: String,
    /// Whether FusionAuth ever confirmed creating this account.
    pub signup_confirmed: bool,
    /// Number of `"User"` profile rows attached to `macro_user_id`.
    pub profile_count: i64,
    /// Whether `macro_user_id` is part of an active `account_merge_request`.
    pub has_merge_request: bool,
    /// Whether any table keyed on `macro_user.id` / `fusionauth_user_id`
    /// without `ON UPDATE CASCADE` holds a row for `macro_user_id`. Always
    /// false for an aborted signup that never authenticated; populated when
    /// `!signup_confirmed` so re-keying can never orphan non-FK references.
    pub has_non_cascading_fusionauth_refs: bool,
    /// The `"User"` profile matching the email, when one exists. `None` means
    /// only a `macro_user` row remains (for example after a partial deletion).
    pub profile: Option<ExistingSignupProfile>,
}

/// Existing `"User"` profile row attached to an [`ExistingSignupAccount`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExistingSignupProfile {
    pub user_id: String,
    pub organization_id: Option<i32>,
    pub is_agent: bool,
    pub is_deactivated: bool,
    pub is_promoted_shared_mailbox: bool,
    pub is_team_agent: bool,
    pub is_email_verified: bool,
}

/// Checks every indexed table that stores `macro_user.id` / `fusionauth_user_id`
/// without `ON UPDATE CASCADE`:
/// - `macro_user_voice.macro_user_id` (FK `ON DELETE CASCADE`, `ON UPDATE NO ACTION`)
/// - `email_links.fusionauth_user_id` (no FK)
/// - `email_links_history.fusionauth_user_id` (no FK; also covers `email_backfill_jobs`)
/// - `email_mailbox_custodians.fusionauth_user_id` (no FK)
/// - `github_links.fusionauth_user_id` (no FK)
/// - `microsoft_oauth_grants.fusionauth_user_id` (no FK)
/// - `microsoft_oauth_grant_versions.fusionauth_user_id` (no FK)
async fn has_non_cascading_fusionauth_refs(
    conn: &mut PgConnection,
    macro_user_id: &Uuid,
) -> Result<bool, sqlx::Error> {
    let macro_user_id_text = macro_user_id.to_string();

    sqlx::query_scalar!(
        r#"
        SELECT (
            EXISTS(SELECT 1 FROM macro_user_voice v WHERE v.macro_user_id = $1)
            OR EXISTS(SELECT 1 FROM email_links el WHERE el.fusionauth_user_id = $2)
            OR EXISTS(SELECT 1 FROM email_links_history elh WHERE elh.fusionauth_user_id = $2)
            OR EXISTS(SELECT 1 FROM email_mailbox_custodians emc WHERE emc.fusionauth_user_id = $2)
            OR EXISTS(SELECT 1 FROM github_links gl WHERE gl.fusionauth_user_id = $1)
            OR EXISTS(SELECT 1 FROM microsoft_oauth_grants mg WHERE mg.fusionauth_user_id = $2)
            OR EXISTS(SELECT 1 FROM microsoft_oauth_grant_versions mgv WHERE mgv.fusionauth_user_id = $2)
        ) AS "has_refs!"
        "#,
        macro_user_id,
        &macro_user_id_text,
    )
    .fetch_one(conn)
    .await
}

/// Finds any existing account occupying `email` in `"User"` (case-insensitive)
/// or, when no profile remains, in `macro_user` (exact lowercase email).
#[tracing::instrument(skip_all, err)]
pub async fn find_existing_signup_account(
    db: &PgPool,
    email: &str,
) -> Result<Option<ExistingSignupAccount>, sqlx::Error> {
    let lower_email = email.to_lowercase();

    let profile_row = sqlx::query!(
        r#"
        SELECT
            m.id AS macro_user_id,
            m.email AS account_email,
            m.stripe_customer_id AS account_stripe_customer_id,
            m.signup_confirmed,
            u.id AS user_id,
            u."organizationId" AS "organization_id?",
            u."isAgent" AS is_agent,
            u."deactivatedAt" IS NOT NULL AS "is_deactivated!",
            EXISTS(
                SELECT 1 FROM promoted_shared_mailboxes p WHERE p.macro_id = u.id
            ) AS "is_promoted_shared_mailbox!",
            EXISTS(
                SELECT 1 FROM team_agents ta WHERE ta.user_id = u.id
            ) AS "is_team_agent!",
            (
                EXISTS(SELECT 1 FROM account_merge_request amr WHERE amr.macro_user_id = m.id)
                OR EXISTS(SELECT 1 FROM account_merge_request amr WHERE amr.to_merge_macro_user_id = m.id)
            ) AS "has_merge_request!",
            (
                SELECT COUNT(*) FROM "User" sibling WHERE sibling.macro_user_id = m.id
            ) AS "profile_count!",
            COALESCE(
                (
                    SELECT mv.is_verified
                    FROM macro_user_email_verification mv
                    WHERE mv.macro_user_id = m.id AND lower(mv.email) = $1
                    LIMIT 1
                ),
                FALSE
            ) AS "is_email_verified!"
        FROM "User" u
        INNER JOIN macro_user m ON m.id = u.macro_user_id
        WHERE lower(u.email) = $1
        LIMIT 1
        "#,
        &lower_email,
    )
    .fetch_optional(db)
    .await?;

    if let Some(row) = profile_row {
        let has_non_cascading_fusionauth_refs = if row.signup_confirmed {
            false
        } else {
            let mut conn = db.acquire().await?;
            has_non_cascading_fusionauth_refs(&mut conn, &row.macro_user_id).await?
        };

        return Ok(Some(ExistingSignupAccount {
            macro_user_id: row.macro_user_id,
            account_email: row.account_email,
            account_stripe_customer_id: row.account_stripe_customer_id,
            signup_confirmed: row.signup_confirmed,
            profile_count: row.profile_count,
            has_merge_request: row.has_merge_request,
            has_non_cascading_fusionauth_refs,
            profile: Some(ExistingSignupProfile {
                user_id: row.user_id,
                organization_id: row.organization_id,
                is_agent: row.is_agent,
                is_deactivated: row.is_deactivated,
                is_promoted_shared_mailbox: row.is_promoted_shared_mailbox,
                is_team_agent: row.is_team_agent,
                is_email_verified: row.is_email_verified,
            }),
        }));
    }

    let orphan_row = sqlx::query!(
        r#"
        SELECT
            m.id AS macro_user_id,
            m.email AS account_email,
            m.stripe_customer_id AS account_stripe_customer_id,
            m.signup_confirmed,
            (
                EXISTS(SELECT 1 FROM account_merge_request amr WHERE amr.macro_user_id = m.id)
                OR EXISTS(SELECT 1 FROM account_merge_request amr WHERE amr.to_merge_macro_user_id = m.id)
            ) AS "has_merge_request!",
            (
                SELECT COUNT(*) FROM "User" sibling WHERE sibling.macro_user_id = m.id
            ) AS "profile_count!"
        FROM macro_user m
        WHERE m.email = $1
        LIMIT 1
        "#,
        &lower_email,
    )
    .fetch_optional(db)
    .await?;

    Ok(orphan_row.map(|row| ExistingSignupAccount {
        macro_user_id: row.macro_user_id,
        account_email: row.account_email,
        account_stripe_customer_id: row.account_stripe_customer_id,
        signup_confirmed: row.signup_confirmed,
        profile_count: row.profile_count,
        has_merge_request: row.has_merge_request,
        has_non_cascading_fusionauth_refs: false,
        profile: None,
    }))
}

/// Re-keys an unconfirmed `macro_user` from `old_macro_user_id` to
/// `new_macro_user_id` and reconciles its verification and agent flags.
///
/// Acquires a row-level lock on the single `macro_user` row (`NOT signup_confirmed`),
/// confirms no non-cascading FusionAuth-id references exist, then updates
/// `macro_user.id` so every `ON UPDATE CASCADE` foreign key (`"User"`,
/// `macro_user_email_verification`, `macro_user_info`, `in_progress_email_link`,
/// `in_progress_user_link`, `account_merge_request`) cascades atomically.
///
/// Returns `Ok(true)` when this call adopted the row, or `Ok(false)` if another
/// caller confirmed/replaced it first or a non-cascading reference exists.
#[expect(
    clippy::too_many_arguments,
    reason = "re-keying reconciles the account's new identity and signup flags in one transaction"
)]
#[tracing::instrument(
    skip_all,
    fields(old_macro_user_id = %old_macro_user_id, new_macro_user_id = %new_macro_user_id),
    err
)]
pub async fn rekey_unconfirmed_signup(
    db: &PgPool,
    old_macro_user_id: &Uuid,
    new_macro_user_id: &Uuid,
    username: &str,
    email: &str,
    user_id: &str,
    is_verified: bool,
    is_agent: bool,
) -> Result<bool, sqlx::Error> {
    let lower_email = email.to_lowercase();
    let mut transaction = db.begin().await?;

    let locked = sqlx::query_scalar!(
        r#"
        SELECT id
        FROM macro_user
        WHERE id = $1
          AND NOT signup_confirmed
        FOR UPDATE
        "#,
        old_macro_user_id,
    )
    .fetch_optional(&mut *transaction)
    .await?;

    if locked.is_none() {
        transaction.rollback().await?;
        return Ok(false);
    }

    if has_non_cascading_fusionauth_refs(&mut transaction, old_macro_user_id).await? {
        transaction.rollback().await?;
        return Ok(false);
    }

    sqlx::query!(
        r#"
        UPDATE macro_user
        SET id = $2,
            username = $3
        WHERE id = $1
          AND NOT signup_confirmed
        "#,
        old_macro_user_id,
        new_macro_user_id,
        username,
    )
    .execute(&mut *transaction)
    .await?;

    sqlx::query!(
        r#"
        UPDATE macro_user_email_verification
        SET is_verified = $3
        WHERE macro_user_id = $1
          AND lower(email) = $2
        "#,
        new_macro_user_id,
        &lower_email,
        is_verified,
    )
    .execute(&mut *transaction)
    .await?;

    sqlx::query!(
        r#"
        UPDATE "User"
        SET "isAgent" = $3
        WHERE id = $1
          AND macro_user_id = $2
        "#,
        user_id,
        new_macro_user_id,
        is_agent,
    )
    .execute(&mut *transaction)
    .await?;

    transaction.commit().await?;

    Ok(true)
}

/// Session-level Postgres advisory lock serializing fail-closed orphan cleanup
/// for a single dead `macro_user.id` across concurrent retries and replicas.
///
/// If dropped without calling [`Self::release`] (for example on future
/// cancellation), the underlying connection is detached from the pool and
/// closed so Postgres immediately releases the session advisory lock instead
/// of returning a locked session to `PgPool`.
pub struct OrphanCleanupLock {
    account_id: Uuid,
    conn: Option<sqlx::pool::PoolConnection<sqlx::Postgres>>,
}

impl OrphanCleanupLock {
    /// Tries to acquire a non-blocking advisory lock for `account_id`.
    /// Returns `Ok(None)` if another cleanup for the same account is already in progress.
    ///
    /// Wraps the pooled connection in `Self` before sending the lock query so
    /// cancelling the future mid-await detaches and closes the connection rather
    /// than returning a session that may already hold the advisory lock to `PgPool`.
    #[tracing::instrument(skip_all, fields(existing_macro_user_id = %account_id), err)]
    pub async fn try_acquire(db: &PgPool, account_id: Uuid) -> Result<Option<Self>, sqlx::Error> {
        let conn = db.acquire().await?;
        let mut guard = Self {
            account_id,
            conn: Some(conn),
        };
        let locked = match guard.conn.as_mut() {
            Some(conn) => {
                sqlx::query_scalar!(
                    r#"SELECT pg_try_advisory_lock(hashtextextended('orphan-signup-cleanup:' || $1::uuid::text, 0)) AS "locked!""#,
                    account_id,
                )
                .fetch_one(&mut **conn)
                .await?
            }
            None => return Ok(None),
        };

        if locked {
            Ok(Some(guard))
        } else {
            // Acquisition definitively returned false, so this session does not
            // hold the lock and can return cleanly to `PgPool`.
            let _ = guard.conn.take();
            Ok(None)
        }
    }

    /// Explicitly unlocks the session advisory lock and returns the clean
    /// connection to the pool. Keeps `Self` owning the connection across the
    /// unlock await so cancellation or unlock failure detaches and closes it.
    pub async fn release(mut self) {
        let unlocked = {
            let Some(conn) = self.conn.as_mut() else {
                return;
            };
            sqlx::query_scalar!(
                r#"SELECT pg_advisory_unlock(hashtextextended('orphan-signup-cleanup:' || $1::uuid::text, 0)) AS "unlocked!""#,
                self.account_id,
            )
            .fetch_one(&mut **conn)
            .await
        };

        match unlocked {
            Ok(true) => {
                // Unlock succeeded; take the connection out so `Drop` does not
                // detach it and `PoolConnection::drop` returns it cleanly to `PgPool`.
                let _ = self.conn.take();
            }
            Ok(false) => {
                tracing::warn!(
                    existing_macro_user_id = %self.account_id,
                    "orphan signup cleanup advisory lock was not held on release"
                );
                let _ = self.conn.take();
            }
            Err(error) => {
                tracing::warn!(
                    existing_macro_user_id = %self.account_id,
                    error = ?error,
                    "failed to unlock orphan signup cleanup advisory lock; closing connection"
                );
                // Leaving `self.conn` populated lets `Drop` detach and close it.
            }
        }
    }
}

impl Drop for OrphanCleanupLock {
    fn drop(&mut self) {
        if let Some(conn) = self.conn.take() {
            let _ = conn.detach();
        }
    }
}
