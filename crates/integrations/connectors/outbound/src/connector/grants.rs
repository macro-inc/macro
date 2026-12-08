//! `connector_grants`: each grant Macro holds at the connector, its refresh
//! token sealed with KMS (bound to its user and grant), and its status as the
//! connector last reported it.

use crate::connector_connections::parse_user;
use connector_client::{GrantId, Secret};
use macro_kms::{
    ContextKey, DirectCipher, EncryptionContext, Kms, KmsCiphertext, KmsKeyArn, Plaintext, Purpose,
    SchemeVersion, SealedDirect,
};
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use sqlx::PgPool;
use std::sync::Arc;

#[cfg(test)]
mod test;

/// Names the purpose in the encryption context, so no other feature's
/// ciphertext opens as a grant's refresh token.
const CONNECTOR_GRANT: Purpose = Purpose::new("connector-grant");
/// The scheme this module writes, stored on every row.
const VERSION: SchemeVersion = SchemeVersion::new(1);
const USER_ID: ContextKey = ContextKey::new("user-id");
const GRANT_ID: ContextKey = ContextKey::new("grant-id");

/// `connector_grants.status`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GrantStatus {
    /// Usable.
    Active,
    /// The vendor credential stopped working; the user must reconnect.
    NeedsReauth,
}

impl GrantStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::NeedsReauth => "needs_reauth",
        }
    }

    fn parse(value: &str) -> Self {
        match value {
            "active" => Self::Active,
            _ => Self::NeedsReauth,
        }
    }
}

/// One grant, as Macro keeps it.
#[derive(Debug)]
pub(crate) struct StoredGrant {
    /// The connector's id for it.
    pub(crate) grant_id: GrantId,
    /// The provider it was made with (`notion-mcp`, `linear`).
    pub(crate) provider_id: String,
    /// Its status.
    pub(crate) status: GrantStatus,
    /// Whether a call was refused for a missing scope since the last
    /// connect: the next connect is a step-up merged into this grant.
    pub(crate) wants_step_up: bool,
    /// The scopes those refusals named, asked for in that step-up.
    pub(crate) wanted_scopes: Vec<String>,
}

/// `connector_grants`, sealing refresh tokens with KMS.
#[derive(Clone)]
pub(crate) struct GrantsRepo {
    pool: PgPool,
    cipher: DirectCipher<Arc<dyn Kms>>,
}

/// The context a grant's refresh token is sealed under: a row moved to
/// another user or grant doesn't open.
fn context(
    user: &MacroUserIdStr<'static>,
    grant_id: &GrantId,
) -> Result<EncryptionContext, Report> {
    EncryptionContext::new(
        CONNECTOR_GRANT,
        VERSION,
        &[(USER_ID, user.as_ref()), (GRANT_ID, grant_id.as_str())],
    )
    .map_err(|error| Report::new(error).into_dynamic())
}

impl GrantsRepo {
    /// The table in `pool`, sealed by `cipher`.
    pub(crate) fn new(pool: PgPool, cipher: DirectCipher<Arc<dyn Kms>>) -> Self {
        Self { pool, cipher }
    }

    async fn seal(
        &self,
        user: &MacroUserIdStr<'static>,
        grant_id: &GrantId,
        token: &Secret,
    ) -> Result<SealedDirect, Report> {
        let plaintext = Plaintext::new(token.expose().as_bytes().to_vec());
        self.cipher
            .seal(&context(user, grant_id)?, &plaintext)
            .await
            .map_err(|error| Report::new(error).into_dynamic())
    }

    async fn open(
        &self,
        user: &MacroUserIdStr<'static>,
        grant_id: &GrantId,
        sealed: &SealedDirect,
    ) -> Result<Secret, Report> {
        let plaintext = self
            .cipher
            .open(&context(user, grant_id)?, sealed)
            .await
            .map_err(|error| Report::new(error).into_dynamic())?;
        let text = plaintext
            .into_secret_string()
            .map_err(|_| rootcause::report!("a sealed refresh token is not text"))?;
        Ok(Secret::new(text.expose()))
    }

    /// Store a new grant for `user`, active, or replace the one under its id.
    #[tracing::instrument(skip_all, fields(grant_id = %grant_id), err)]
    pub(crate) async fn put(
        &self,
        user: &MacroUserIdStr<'static>,
        grant_id: &GrantId,
        provider_id: &str,
        refresh_token: &Secret,
    ) -> Result<(), Report> {
        let sealed = self.seal(user, grant_id, refresh_token).await?;
        let stored = sqlx::query!(
            r#"
            INSERT INTO connector_grants
                (grant_id, user_id, provider_id, refresh_token_ciphertext, kms_key_id, encryption_version)
            VALUES ($1, $2, $3, $4, $5, $6)
            ON CONFLICT (grant_id) DO UPDATE
            SET provider_id = EXCLUDED.provider_id,
                refresh_token_ciphertext = EXCLUDED.refresh_token_ciphertext,
                kms_key_id = EXCLUDED.kms_key_id,
                encryption_version = EXCLUDED.encryption_version,
                status = 'active',
                wanted_scopes = '{}',
                wants_step_up = FALSE,
                updated_at = NOW()
            WHERE connector_grants.user_id = EXCLUDED.user_id
            "#,
            grant_id.as_str(),
            user.as_ref(),
            provider_id,
            &sealed.ciphertext as &KmsCiphertext,
            &sealed.kms_key_id as &KmsKeyArn,
            sealed.version as SchemeVersion,
        )
        .execute(&self.pool)
        .await?;
        // A grant id another user holds is never taken over.
        if stored.rows_affected() == 0 {
            return Err(rootcause::report!("the grant belongs to another user"));
        }
        Ok(())
    }

    /// The user's grants among `grant_ids`.
    #[tracing::instrument(skip_all, fields(asked = grant_ids.len()), err)]
    pub(crate) async fn of_user(
        &self,
        user: &MacroUserIdStr<'static>,
        grant_ids: &[String],
    ) -> Result<Vec<StoredGrant>, Report> {
        let rows = sqlx::query!(
            r#"
            SELECT grant_id, provider_id, status, wanted_scopes, wants_step_up
            FROM connector_grants
            WHERE user_id = $1 AND grant_id = ANY($2)
            "#,
            user.as_ref(),
            grant_ids,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .filter_map(|row| {
                Some(StoredGrant {
                    grant_id: GrantId::parse(row.grant_id).ok()?,
                    provider_id: row.provider_id,
                    status: GrantStatus::parse(&row.status),
                    wants_step_up: row.wants_step_up,
                    wanted_scopes: row.wanted_scopes,
                })
            })
            .collect())
    }

    /// Record that a call through the grant was refused for missing scopes
    /// (`needed`, possibly none named): the next connect steps it up.
    #[tracing::instrument(skip_all, fields(grant_id = %grant_id, needed = needed.len()), err)]
    pub(crate) async fn want_scopes(
        &self,
        grant_id: &GrantId,
        needed: &[String],
    ) -> Result<(), Report> {
        sqlx::query!(
            r#"
            UPDATE connector_grants
            SET wanted_scopes = ARRAY(
                    SELECT DISTINCT scope FROM unnest(wanted_scopes || $2::TEXT[]) AS scope
                    ORDER BY scope
                ),
                wants_step_up = TRUE,
                updated_at = NOW()
            WHERE grant_id = $1
            "#,
            grant_id.as_str(),
            needed,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The refresh token of the user's grant, when it is theirs.
    #[tracing::instrument(skip_all, fields(grant_id = %grant_id), err)]
    pub(crate) async fn refresh_token(
        &self,
        user: &MacroUserIdStr<'static>,
        grant_id: &GrantId,
    ) -> Result<Option<Secret>, Report> {
        let row = sqlx::query!(
            r#"
            SELECT
                refresh_token_ciphertext AS "ciphertext: KmsCiphertext",
                kms_key_id AS "kms_key_id: KmsKeyArn",
                encryption_version AS "version: SchemeVersion"
            FROM connector_grants
            WHERE grant_id = $1 AND user_id = $2
            "#,
            grant_id.as_str(),
            user.as_ref(),
        )
        .fetch_optional(&self.pool)
        .await?;
        let Some(row) = row else {
            return Ok(None);
        };
        let sealed = SealedDirect {
            ciphertext: row.ciphertext,
            kms_key_id: row.kms_key_id,
            version: row.version,
        };
        self.open(user, grant_id, &sealed).await.map(Some)
    }

    /// Keep the refresh token a refresh answered with.
    #[tracing::instrument(skip_all, fields(grant_id = %grant_id), err)]
    pub(crate) async fn rotate(
        &self,
        user: &MacroUserIdStr<'static>,
        grant_id: &GrantId,
        refresh_token: &Secret,
    ) -> Result<(), Report> {
        let sealed = self.seal(user, grant_id, refresh_token).await?;
        sqlx::query!(
            r#"
            UPDATE connector_grants
            SET refresh_token_ciphertext = $3,
                kms_key_id = $4,
                encryption_version = $5,
                updated_at = NOW()
            WHERE grant_id = $1 AND user_id = $2
            "#,
            grant_id.as_str(),
            user.as_ref(),
            &sealed.ciphertext as &KmsCiphertext,
            &sealed.kms_key_id as &KmsKeyArn,
            sealed.version as SchemeVersion,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Set a grant's status. With `seq`, only when it is later than the
    /// last event applied (the connector's per-grant order); answers whether
    /// anything changed.
    #[tracing::instrument(skip_all, fields(grant_id = %grant_id, status = status.as_str()), err)]
    pub(crate) async fn set_status(
        &self,
        grant_id: &GrantId,
        status: GrantStatus,
        seq: Option<u64>,
    ) -> Result<bool, Report> {
        let seq = seq.map(i64::try_from).transpose().map_err(Report::new)?;
        let result = sqlx::query!(
            r#"
            UPDATE connector_grants
            SET status = $2,
                event_seq = COALESCE($3, event_seq),
                updated_at = NOW()
            WHERE grant_id = $1 AND ($3::BIGINT IS NULL OR event_seq < $3)
            "#,
            grant_id.as_str(),
            status.as_str(),
            seq,
        )
        .execute(&self.pool)
        .await?;
        Ok(result.rows_affected() > 0)
    }

    /// Forget a grant; answers the user it was for, if it existed.
    #[tracing::instrument(skip_all, fields(grant_id = %grant_id), err)]
    pub(crate) async fn delete(
        &self,
        grant_id: &GrantId,
    ) -> Result<Option<MacroUserIdStr<'static>>, Report> {
        let user = sqlx::query_scalar!(
            r#"
            DELETE FROM connector_grants
            WHERE grant_id = $1
            RETURNING user_id
            "#,
            grant_id.as_str(),
        )
        .fetch_optional(&self.pool)
        .await?;
        user.as_deref().map(parse_user).transpose()
    }
}
