use crate::mcp_servers::models::{AesKey, MacroUserIdStr, McpServerRecord, StoredCredentials};
use crate::mcp_servers::store::McpServerStore;
use aes_gcm::{
    Aes256Gcm,
    aead::{Aead, AeadCore, KeyInit, OsRng},
};
use integrations_core::models::StaticServerAuth;
use macro_user_id::cowlike::CowLike;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sqlx::PgPool;

const NONCE_LEN: usize = 12;

/// Serialized payload stored inside the AES-256-GCM encrypted `static_auth`
/// column. Never logged or exposed outside this repository.
#[derive(Serialize, Deserialize)]
struct StoredStaticAuth {
    api_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    header_name: Option<String>,
}

/// Postgres-backed [`McpServerStore`] with AES-256-GCM encryption for credentials.
#[derive(Clone)]
pub struct PgServerRepo {
    pool: PgPool,
    encryption_key: AesKey,
}

impl PgServerRepo {
    /// Wrap an existing connection pool with an AES-256-GCM encryption key.
    pub fn new(pool: PgPool, encryption_key: AesKey) -> Self {
        Self {
            pool,
            encryption_key,
        }
    }

    #[tracing::instrument(skip_all, err)]
    fn encrypt_json<T: Serialize>(&self, value: &T) -> Result<Vec<u8>, sqlx::Error> {
        let plaintext =
            serde_json::to_vec(value).map_err(|e| sqlx::Error::Protocol(e.to_string()))?;
        let cipher = Aes256Gcm::new(self.encryption_key.as_bytes().into());
        let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
        let ciphertext = cipher
            .encrypt(&nonce, plaintext.as_ref())
            .map_err(|e| sqlx::Error::Protocol(format!("credential encryption failed: {e}")))?;
        let mut out = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        out.extend_from_slice(&nonce);
        out.extend(ciphertext);
        Ok(out)
    }

    #[tracing::instrument(skip_all, err)]
    fn decrypt_json<T: DeserializeOwned>(&self, data: &[u8]) -> Result<T, sqlx::Error> {
        if data.len() <= NONCE_LEN {
            return Err(sqlx::Error::Decode(
                "credential ciphertext too short".into(),
            ));
        }
        let (nonce_bytes, ciphertext) = data.split_at(NONCE_LEN);
        let nonce: &[u8; NONCE_LEN] = nonce_bytes
            .try_into()
            .map_err(|_| sqlx::Error::Decode("invalid nonce length".into()))?;
        let cipher = Aes256Gcm::new(self.encryption_key.as_bytes().into());
        let plaintext = cipher.decrypt(nonce.into(), ciphertext).map_err(|e| {
            sqlx::Error::Decode(format!("credential decryption failed: {e}").into())
        })?;
        serde_json::from_slice(&plaintext).map_err(|e| sqlx::Error::Decode(Box::new(e)))
    }

    fn encrypt_static_auth(&self, auth: &StaticServerAuth) -> Result<Vec<u8>, sqlx::Error> {
        let payload = StoredStaticAuth {
            api_key: auth.api_key().to_owned(),
            header_name: auth.header_name().map(str::to_owned),
        };
        self.encrypt_json(&payload)
    }

    fn decrypt_static_auth(&self, data: &[u8]) -> Result<StaticServerAuth, sqlx::Error> {
        let payload: StoredStaticAuth = self.decrypt_json(data)?;
        StaticServerAuth::new(&payload.api_key, payload.header_name.as_deref())
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))
    }
}

impl McpServerStore for PgServerRepo {
    type Err = sqlx::Error;

    #[tracing::instrument(skip_all, err)]
    async fn save(&self, record: &McpServerRecord) -> Result<(), Self::Err> {
        let encrypted: Option<Vec<u8>> = record
            .credentials
            .as_ref()
            .map(|c| self.encrypt_json(c))
            .transpose()?;
        let encrypted_static: Option<Vec<u8>> = record
            .static_auth
            .as_ref()
            .map(|auth| self.encrypt_static_auth(auth))
            .transpose()?;

        // Never clobber stored credentials with NULL on conflict: re-adding an
        // existing server without credentials (e.g. via the Add Server dialog)
        // must not wipe a valid OAuth grant or static API key. Setting OAuth
        // credentials clears any prior static API key and vice versa so a row
        // never holds both.
        sqlx::query!(
            r#"
            INSERT INTO mcp_servers (user_id, url, server_name, credentials, static_auth, enabled, icon_url)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            ON CONFLICT (user_id, url) DO UPDATE
            SET server_name = EXCLUDED.server_name,
                credentials = CASE
                    WHEN EXCLUDED.credentials IS NOT NULL THEN EXCLUDED.credentials
                    WHEN EXCLUDED.static_auth IS NOT NULL THEN NULL
                    ELSE mcp_servers.credentials
                END,
                static_auth = CASE
                    WHEN EXCLUDED.static_auth IS NOT NULL THEN EXCLUDED.static_auth
                    WHEN EXCLUDED.credentials IS NOT NULL THEN NULL
                    ELSE mcp_servers.static_auth
                END,
                enabled     = EXCLUDED.enabled,
                icon_url    = COALESCE(EXCLUDED.icon_url, mcp_servers.icon_url),
                updated_at  = NOW()
            "#,
            record.user_id.as_ref(),
            record.url,
            record.server_name,
            encrypted.as_deref(),
            encrypted_static.as_deref(),
            record.enabled,
            record.icon_url.as_deref(),
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn load(
        &self,
        user_id: &MacroUserIdStr<'static>,
        server_url: &str,
    ) -> Result<Option<McpServerRecord>, Self::Err> {
        let row = sqlx::query!(
            r#"
            SELECT user_id, url, server_name, credentials, static_auth, enabled, icon_url
            FROM mcp_servers
            WHERE user_id = $1 AND url = $2
            "#,
            user_id.as_ref(),
            server_url,
        )
        .fetch_optional(&self.pool)
        .await?;

        row.map(|r| {
            self.to_record(RawServerRow {
                user_id: r.user_id,
                url: r.url,
                server_name: r.server_name,
                credentials: r.credentials,
                static_auth: r.static_auth,
                enabled: r.enabled,
                icon_url: r.icon_url,
            })
        })
        .transpose()
    }

    #[tracing::instrument(skip_all, err)]
    async fn delete(
        &self,
        user_id: &MacroUserIdStr<'static>,
        server_url: &str,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            DELETE FROM mcp_servers
            WHERE user_id = $1 AND url = $2
            "#,
            user_id.as_ref(),
            server_url,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Writes only `icon_url`, so a dial never overwrites a toggle or a
    /// grant saved since its row was read.
    #[tracing::instrument(skip_all, err)]
    async fn set_icon(
        &self,
        user_id: &MacroUserIdStr<'static>,
        server_url: &str,
        icon_url: &str,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE mcp_servers
            SET icon_url = $3, updated_at = NOW()
            WHERE user_id = $1 AND url = $2
              AND icon_url IS DISTINCT FROM $3
            "#,
            user_id.as_ref(),
            server_url,
            icon_url,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Clears only `static_auth`, used when explicitly switching a server away
    /// from static API-key authentication.
    #[tracing::instrument(skip_all, err)]
    async fn clear_static_auth(
        &self,
        user_id: &MacroUserIdStr<'static>,
        server_url: &str,
    ) -> Result<(), Self::Err> {
        sqlx::query!(
            r#"
            UPDATE mcp_servers
            SET static_auth = NULL, updated_at = NOW()
            WHERE user_id = $1 AND url = $2
              AND static_auth IS NOT NULL
            "#,
            user_id.as_ref(),
            server_url,
        )
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    #[tracing::instrument(skip_all, err)]
    async fn list(
        &self,
        user_id: &MacroUserIdStr<'static>,
    ) -> Result<Vec<McpServerRecord>, Self::Err> {
        let rows = sqlx::query!(
            r#"
            SELECT user_id, url, server_name, credentials, static_auth, enabled, icon_url
            FROM mcp_servers
            WHERE user_id = $1
            ORDER BY created_at
            "#,
            user_id.as_ref(),
        )
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter()
            .map(|r| {
                self.to_record(RawServerRow {
                    user_id: r.user_id,
                    url: r.url,
                    server_name: r.server_name,
                    credentials: r.credentials,
                    static_auth: r.static_auth,
                    enabled: r.enabled,
                    icon_url: r.icon_url,
                })
            })
            .collect()
    }
}

struct RawServerRow {
    user_id: String,
    url: String,
    server_name: String,
    credentials: Option<Vec<u8>>,
    static_auth: Option<Vec<u8>>,
    enabled: bool,
    icon_url: Option<String>,
}

impl PgServerRepo {
    #[tracing::instrument(skip_all, err)]
    fn to_record(&self, row: RawServerRow) -> Result<McpServerRecord, sqlx::Error> {
        let user_id = MacroUserIdStr::parse_from_str(&row.user_id)
            .map_err(|e| sqlx::Error::Decode(Box::new(e)))?
            .into_owned();

        let credentials: Option<StoredCredentials> =
            row.credentials.map(|c| self.decrypt_json(&c)).transpose()?;
        let static_auth = row
            .static_auth
            .map(|c| self.decrypt_static_auth(&c))
            .transpose()?;

        Ok(McpServerRecord {
            user_id,
            url: row.url,
            server_name: row.server_name,
            credentials,
            static_auth,
            enabled: row.enabled,
            icon_url: row.icon_url,
        })
    }
}

#[cfg(test)]
mod test;
