use chrono::{DateTime, Utc};
use connect_registry::ClientRegistration;
use sqlx::{Postgres, Transaction};
use uuid::Uuid;

use super::{PostgresRepository, storage};
use connect_connections::domain::{
    Envelope, StoredGrant,
    funnel::{FunnelEvent, FunnelRow},
    oauth::{
        API_KEY_ISSUER, ConnectedTenant, CustomerAppRecord, CustomerClientRecord, DeletedGrant,
        DueGrant, LockedClient, LockedGrant, LockedGrantRecord, OAuthClientRecord, OAuthRepository,
        OAuthState, PendingConnection, SealedSlackBot, Session, TakenState, TenantClientRecord,
        registration_name,
    },
};
use connect_core::domain::{Error, Grant};

#[derive(sqlx::FromRow)]
struct SessionRow {
    token: String,
    customer_id: Uuid,
    external_user_id: String,
    app_id: String,
    redirect_url: String,
    expires_at: DateTime<Utc>,
    session_traceparent: Option<String>,
    tenant: Option<String>,
}

impl From<SessionRow> for Session {
    fn from(row: SessionRow) -> Self {
        Self {
            token: row.token,
            customer_id: row.customer_id,
            user_id: row.external_user_id,
            app_id: row.app_id,
            redirect_url: row.redirect_url,
            expires_at: row.expires_at,
            traceparent: row.session_traceparent,
            tenant: row.tenant,
        }
    }
}

#[derive(sqlx::FromRow)]
struct StateRow {
    state: String,
    customer_id: Uuid,
    external_user_id: String,
    app_id: String,
    redirect_url: String,
    client_id: String,
    issuer: String,
    registration_kind: String,
    verifier_ciphertext: Vec<u8>,
    verifier_nonce: Vec<u8>,
    verifier_encrypted_data_key: Vec<u8>,
    verifier_kms_key_id: String,
    verifier_encryption_version: i16,
    expires_at: DateTime<Utc>,
    consumed_at: Option<DateTime<Utc>>,
    authorize_traceparent: Option<String>,
    tenant: Option<String>,
    session_token: Option<String>,
    created_at: DateTime<Utc>,
}

const CONNECTED_TENANT: &str = "SELECT tenant, mcp_url FROM connection_tenants WHERE customer_id = $1 AND external_user_id = $2 AND app_id = $3";

/// The account's client named in $4, or its newest.
const TENANT_CLIENT: &str = concat!(
    "SELECT client_id, mcp_url, secret_ciphertext, secret_nonce, secret_encrypted_data_key, ",
    "secret_kms_key_id, secret_encryption_version FROM tenant_clients ",
    "WHERE customer_id = $1 AND app_id = $2 AND tenant = $3 ",
    "AND ($4::text IS NULL OR client_id = $4) ORDER BY updated_at DESC LIMIT 1",
);

#[derive(sqlx::FromRow)]
struct TenantClientRow {
    client_id: String,
    mcp_url: String,
    secret_ciphertext: Vec<u8>,
    secret_nonce: Vec<u8>,
    secret_encrypted_data_key: Vec<u8>,
    secret_kms_key_id: String,
    secret_encryption_version: i16,
}

impl From<TenantClientRow> for TenantClientRecord {
    fn from(row: TenantClientRow) -> Self {
        Self {
            client_id: row.client_id,
            mcp_url: row.mcp_url,
            secret: Envelope {
                ciphertext: row.secret_ciphertext,
                nonce: row.secret_nonce,
                encrypted_data_key: row.secret_encrypted_data_key,
                kms_key_id: row.secret_kms_key_id,
                encryption_version: row.secret_encryption_version,
                access_token_expires_at: None,
                refresh_by: None,
            },
        }
    }
}

/// A sealed value with no columns of its own: a pasted API key.
#[derive(sqlx::FromRow)]
struct SealedRow {
    ciphertext: Vec<u8>,
    nonce: Vec<u8>,
    encrypted_data_key: Vec<u8>,
    kms_key_id: String,
    encryption_version: i16,
}

impl From<SealedRow> for Envelope {
    fn from(row: SealedRow) -> Self {
        Self {
            ciphertext: row.ciphertext,
            nonce: row.nonce,
            encrypted_data_key: row.encrypted_data_key,
            kms_key_id: row.kms_key_id,
            encryption_version: row.encryption_version,
            access_token_expires_at: None,
            refresh_by: None,
        }
    }
}

#[derive(sqlx::FromRow)]
struct CustomerAppRow {
    client_id: String,
    secret_ciphertext: Vec<u8>,
    secret_nonce: Vec<u8>,
    secret_encrypted_data_key: Vec<u8>,
    secret_kms_key_id: String,
    secret_encryption_version: i16,
}

impl CustomerAppRow {
    fn envelope(&self) -> Envelope {
        Envelope {
            ciphertext: self.secret_ciphertext.clone(),
            nonce: self.secret_nonce.clone(),
            encrypted_data_key: self.secret_encrypted_data_key.clone(),
            kms_key_id: self.secret_kms_key_id.clone(),
            encryption_version: self.secret_encryption_version,
            access_token_expires_at: None,
            refresh_by: None,
        }
    }
}

const CUSTOMER_CLIENT: &str = concat!(
    "SELECT client_id, secret_ciphertext, secret_nonce, secret_encrypted_data_key, ",
    "secret_kms_key_id, secret_encryption_version FROM customer_clients ",
    "WHERE customer_id = $1 AND app_id = $2 AND ",
    "(($3::text IS NULL AND replaced_at IS NULL) OR client_id = $3) LIMIT 1",
);

#[derive(sqlx::FromRow)]
struct CustomerClientRow {
    client_id: String,
    secret_ciphertext: Vec<u8>,
    secret_nonce: Vec<u8>,
    secret_encrypted_data_key: Vec<u8>,
    secret_kms_key_id: String,
    secret_encryption_version: i16,
}

impl From<CustomerClientRow> for CustomerClientRecord {
    fn from(row: CustomerClientRow) -> Self {
        Self {
            client_id: row.client_id,
            secret: Envelope {
                ciphertext: row.secret_ciphertext,
                nonce: row.secret_nonce,
                encrypted_data_key: row.secret_encrypted_data_key,
                kms_key_id: row.secret_kms_key_id,
                encryption_version: row.secret_encryption_version,
                access_token_expires_at: None,
                refresh_by: None,
            },
        }
    }
}

fn parse_kind(value: &str) -> Result<ClientRegistration, Error> {
    match value {
        "cimd" => Ok(ClientRegistration::Cimd),
        "dcr" => Ok(ClientRegistration::Dcr),
        "own_app" => Ok(ClientRegistration::OwnApp),
        "customer_app" => Ok(ClientRegistration::CustomerApp),
        _ => Err(Error::OAuth),
    }
}

impl TryFrom<StateRow> for OAuthState {
    type Error = Error;
    fn try_from(row: StateRow) -> Result<Self, Error> {
        Ok(Self {
            state: row.state,
            customer_id: row.customer_id,
            user_id: row.external_user_id,
            app_id: row.app_id,
            redirect_url: row.redirect_url,
            client_id: row.client_id,
            issuer: row.issuer,
            kind: parse_kind(&row.registration_kind)?,
            verifier: Envelope {
                ciphertext: row.verifier_ciphertext,
                nonce: row.verifier_nonce,
                encrypted_data_key: row.verifier_encrypted_data_key,
                kms_key_id: row.verifier_kms_key_id,
                encryption_version: row.verifier_encryption_version,
                access_token_expires_at: None,
                refresh_by: None,
            },
            expires_at: row.expires_at,
            traceparent: row.authorize_traceparent,
            tenant: row.tenant,
            session_token: row.session_token,
            created_at: row.created_at,
        })
    }
}

const STATE_COLUMNS: &str = "state, customer_id, external_user_id, app_id, redirect_url, client_id, issuer, registration_kind, verifier_ciphertext, verifier_nonce, verifier_encrypted_data_key, verifier_kms_key_id, verifier_encryption_version, expires_at, consumed_at, authorize_traceparent, tenant, session_token, created_at";

/// A client by id: the current registration if the same id is current again,
/// else the one most recently replaced.
fn client_by_id() -> String {
    format!(
        "SELECT {CLIENT_COLUMNS} FROM oauth_clients WHERE issuer = $1 AND client_id = $2 \
         ORDER BY replaced_at IS NOT NULL, replaced_at DESC LIMIT 1"
    )
}

#[derive(sqlx::FromRow)]
struct ClientRow {
    redirect_uri: String,
    client_id: String,
    secret_ciphertext: Option<Vec<u8>>,
    secret_nonce: Option<Vec<u8>>,
    secret_encrypted_data_key: Option<Vec<u8>>,
    secret_kms_key_id: Option<String>,
    secret_encryption_version: Option<i16>,
}

struct ClientLock {
    transaction: Transaction<'static, Postgres>,
    issuer: String,
    redirect_uri: String,
    scopes: String,
}

const CLIENT_COLUMNS: &str = "redirect_uri, client_id, secret_ciphertext, secret_nonce, secret_encrypted_data_key, secret_kms_key_id, secret_encryption_version";

#[expect(
    clippy::disallowed_methods,
    reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
)]
async fn fetch_client<'e>(
    executor: impl sqlx::PgExecutor<'e>,
    issuer: &str,
    redirect_uri: &str,
    scopes: &str,
) -> Result<Option<OAuthClientRecord>, Error> {
    let row = sqlx::query_as::<_, ClientRow>(&format!("SELECT {CLIENT_COLUMNS} FROM oauth_clients WHERE issuer = $1 AND redirect_uri = $2 AND scopes = $3 AND replaced_at IS NULL"))
            .bind(issuer).bind(redirect_uri).bind(scopes).fetch_optional(executor).await.map_err(storage)?;
    row.map(client_record).transpose()
}

fn client_record(row: ClientRow) -> Result<OAuthClientRecord, Error> {
    let secret = match (
        row.secret_ciphertext,
        row.secret_nonce,
        row.secret_encrypted_data_key,
        row.secret_kms_key_id,
        row.secret_encryption_version,
    ) {
        (
            Some(ciphertext),
            Some(nonce),
            Some(encrypted_data_key),
            Some(kms_key_id),
            Some(encryption_version),
        ) => Some(Envelope {
            ciphertext,
            nonce,
            encrypted_data_key,
            kms_key_id,
            encryption_version,
            access_token_expires_at: None,
            refresh_by: None,
        }),
        (None, None, None, None, None) => None,
        _ => return Err(Error::Cipher),
    };
    Ok(OAuthClientRecord {
        id: row.client_id,
        secret,
    })
}

#[async_trait::async_trait]
impl LockedClient for ClientLock {
    async fn get(&mut self) -> Result<Option<OAuthClientRecord>, Error> {
        fetch_client(
            &mut *self.transaction,
            &self.issuer,
            &self.redirect_uri,
            &self.scopes,
        )
        .await
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn upsert(&mut self, client: OAuthClientRecord) -> Result<(), Error> {
        let secret = client.secret.as_ref();
        sqlx::query("UPDATE oauth_clients SET replaced_at = now() WHERE issuer = $1 AND redirect_uri = $2 AND scopes = $3 AND replaced_at IS NULL")
            .bind(&self.issuer).bind(&self.redirect_uri).bind(&self.scopes)
            .execute(&mut *self.transaction).await.map_err(storage)?;
        sqlx::query("INSERT INTO oauth_clients (issuer, redirect_uri, scopes, client_id, secret_ciphertext, secret_nonce, secret_encrypted_data_key, secret_kms_key_id, secret_encryption_version) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) ON CONFLICT (issuer, redirect_uri, scopes, client_id) DO UPDATE SET replaced_at = NULL, secret_ciphertext = EXCLUDED.secret_ciphertext, secret_nonce = EXCLUDED.secret_nonce, secret_encrypted_data_key = EXCLUDED.secret_encrypted_data_key, secret_kms_key_id = EXCLUDED.secret_kms_key_id, secret_encryption_version = EXCLUDED.secret_encryption_version")
            .bind(&self.issuer).bind(&self.redirect_uri).bind(&self.scopes).bind(&client.id)
            .bind(secret.map(|value| &value.ciphertext)).bind(secret.map(|value| &value.nonce))
            .bind(secret.map(|value| &value.encrypted_data_key)).bind(secret.map(|value| &value.kms_key_id))
            .bind(secret.map(|value| value.encryption_version))
            .execute(&mut *self.transaction).await.map_err(storage)?;
        Ok(())
    }

    async fn commit(self: Box<Self>) -> Result<(), Error> {
        self.transaction.commit().await.map_err(storage)
    }
}

#[derive(sqlx::FromRow)]
struct LockedGrantRow {
    connection_id: Uuid,
    ciphertext: Vec<u8>,
    nonce: Vec<u8>,
    encrypted_data_key: Vec<u8>,
    kms_key_id: String,
    encryption_version: i16,
    access_token_expires_at: Option<DateTime<Utc>>,
    refresh_by: Option<DateTime<Utc>>,
    oauth_issuer: Option<String>,
    oauth_client_id: Option<String>,
    oauth_registration_kind: Option<String>,
    status: String,
    scopes: Vec<String>,
}

struct GrantLock {
    transaction: Transaction<'static, Postgres>,
    record: LockedGrantRecord,
}

#[async_trait::async_trait]
impl LockedGrant for GrantLock {
    fn record(&self) -> &LockedGrantRecord {
        &self.record
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn client(
        &mut self,
        issuer: &str,
        client_id: &str,
    ) -> Result<Option<(String, OAuthClientRecord)>, Error> {
        let row = sqlx::query_as::<_, ClientRow>(&client_by_id())
            .bind(issuer)
            .bind(client_id)
            .fetch_optional(&mut *self.transaction)
            .await
            .map_err(storage)?;
        row.map(|row| {
            let redirect_uri = row.redirect_uri.clone();
            client_record(row).map(|record| (redirect_uri, record))
        })
        .transpose()
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn customer_app_secret(
        &mut self,
        app_id: &str,
        client_id: &str,
    ) -> Result<Option<Envelope>, Error> {
        let row = sqlx::query_as::<_, CustomerAppRow>(concat!(
            "SELECT client_id, secret_ciphertext, secret_nonce, secret_encrypted_data_key, ",
            "secret_kms_key_id, secret_encryption_version FROM customer_app_clients ",
            "WHERE app_id = $1 AND client_id = $2 ORDER BY updated_at DESC LIMIT 1",
        ))
        .bind(app_id)
        .bind(client_id)
        .fetch_optional(&mut *self.transaction)
        .await
        .map_err(storage)?;
        Ok(row.map(|row| row.envelope()))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn customer_client(
        &mut self,
        customer_id: Uuid,
        app_id: &str,
        client_id: &str,
    ) -> Result<Option<CustomerClientRecord>, Error> {
        let row = sqlx::query_as::<_, CustomerClientRow>(CUSTOMER_CLIENT)
            .bind(customer_id)
            .bind(app_id)
            .bind(Some(client_id))
            .fetch_optional(&mut *self.transaction)
            .await
            .map_err(storage)?;
        Ok(row.map(Into::into))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn tenant(
        &mut self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<ConnectedTenant>, Error> {
        let row = sqlx::query_as::<_, (String, Option<String>)>(CONNECTED_TENANT)
            .bind(customer_id)
            .bind(user_id)
            .bind(app_id)
            .fetch_optional(&mut *self.transaction)
            .await
            .map_err(storage)?;
        Ok(row.map(|(tenant, mcp_url)| ConnectedTenant { tenant, mcp_url }))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn tenant_client(
        &mut self,
        customer_id: Uuid,
        app_id: &str,
        tenant: &str,
        client_id: &str,
    ) -> Result<Option<TenantClientRecord>, Error> {
        let row = sqlx::query_as::<_, TenantClientRow>(TENANT_CLIENT)
            .bind(customer_id)
            .bind(app_id)
            .bind(tenant)
            .bind(Some(client_id))
            .fetch_optional(&mut *self.transaction)
            .await
            .map_err(storage)?;
        Ok(row.map(Into::into))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn save(&mut self, envelope: &Envelope, scopes: &[String]) -> Result<(), Error> {
        sqlx::query("UPDATE grants SET ciphertext = $2, nonce = $3, encrypted_data_key = $4, kms_key_id = $5, encryption_version = $6, access_token_expires_at = $7, refresh_by = $8, updated_at = now() WHERE connection_id = $1")
            .bind(self.record.stored.connection_id).bind(&envelope.ciphertext).bind(&envelope.nonce).bind(&envelope.encrypted_data_key)
            .bind(&envelope.kms_key_id).bind(envelope.encryption_version).bind(envelope.access_token_expires_at).bind(envelope.refresh_by)
            .execute(&mut *self.transaction).await.map_err(storage)?;
        sqlx::query("UPDATE connections SET scopes = $2, updated_at = now() WHERE id = $1")
            .bind(self.record.stored.connection_id)
            .bind(scopes)
            .execute(&mut *self.transaction)
            .await
            .map_err(storage)?;
        Ok(())
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn retry_by(&mut self, at: DateTime<Utc>) -> Result<(), Error> {
        // LEAST skips a NULL: a grant with no refresh-by gets `at`.
        sqlx::query("UPDATE grants SET refresh_by = LEAST(refresh_by, $2), updated_at = now() WHERE connection_id = $1")
            .bind(self.record.stored.connection_id)
            .bind(at)
            .execute(&mut *self.transaction)
            .await
            .map_err(storage)?;
        Ok(())
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn needs_reauth(&mut self, reason: Option<&str>) -> Result<(), Error> {
        sqlx::query(
            "UPDATE connections SET status = 'needs_reauth', reauth_reason = $2, updated_at = now() WHERE id = $1",
        )
        .bind(self.record.stored.connection_id)
        .bind(reason)
        .execute(&mut *self.transaction)
        .await
        .map_err(storage)?;
        Ok(())
    }

    async fn commit(self: Box<Self>) -> Result<(), Error> {
        self.transaction.commit().await.map_err(storage)
    }
}

struct ConnectionLock {
    transaction: Transaction<'static, Postgres>,
    id: Uuid,
}

#[async_trait::async_trait]
impl PendingConnection for ConnectionLock {
    fn id(&self) -> Uuid {
        self.id
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn save(
        &mut self,
        state: &OAuthState,
        grant: &Grant,
        envelope: &Envelope,
    ) -> Result<(), Error> {
        sqlx::query("INSERT INTO connections (id, customer_id, external_user_id, app_id, status, scopes, oauth_issuer, oauth_client_id, oauth_registration_kind) VALUES ($1, $2, $3, $4, 'active', $5, $6, $7, $8) ON CONFLICT (customer_id, external_user_id, app_id) DO UPDATE SET status = 'active', reauth_reason = NULL, scopes = EXCLUDED.scopes, oauth_issuer = EXCLUDED.oauth_issuer, oauth_client_id = EXCLUDED.oauth_client_id, oauth_registration_kind = EXCLUDED.oauth_registration_kind, updated_at = now()")
            .bind(self.id).bind(state.customer_id).bind(&state.user_id).bind(&state.app_id).bind(&grant.scopes)
            .bind(&state.issuer).bind(&state.client_id).bind(registration_name(state.kind))
            .execute(&mut *self.transaction).await.map_err(storage)?;
        sqlx::query("INSERT INTO grants (connection_id, ciphertext, nonce, encrypted_data_key, kms_key_id, encryption_version, access_token_expires_at, refresh_by) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ON CONFLICT (connection_id) DO UPDATE SET ciphertext = EXCLUDED.ciphertext, nonce = EXCLUDED.nonce, encrypted_data_key = EXCLUDED.encrypted_data_key, kms_key_id = EXCLUDED.kms_key_id, encryption_version = EXCLUDED.encryption_version, access_token_expires_at = EXCLUDED.access_token_expires_at, refresh_by = EXCLUDED.refresh_by, updated_at = now()")
            .bind(self.id).bind(&envelope.ciphertext).bind(&envelope.nonce).bind(&envelope.encrypted_data_key).bind(&envelope.kms_key_id)
            .bind(envelope.encryption_version).bind(envelope.access_token_expires_at).bind(envelope.refresh_by)
            .execute(&mut *self.transaction).await.map_err(storage)?;
        if let Some(tenant) = &state.tenant {
            // A consent through the account's own client just worked: what its
            // admin entered in this session becomes the account's, and this
            // connection goes to that client's MCP connection.
            let mcp_url = if state.kind == ClientRegistration::CustomerApp {
                if let Some(session_token) = &state.session_token {
                    sqlx::query(concat!(
                        "INSERT INTO tenant_clients (customer_id, app_id, tenant, client_id, mcp_url, ",
                        "secret_ciphertext, secret_nonce, secret_encrypted_data_key, secret_kms_key_id, ",
                        "secret_encryption_version) SELECT $1, $2, $3, client_id, mcp_url, ",
                        "secret_ciphertext, secret_nonce, secret_encrypted_data_key, secret_kms_key_id, ",
                        "secret_encryption_version FROM tenant_client_setups ",
                        "WHERE session_token = $4 AND client_id = $5 ",
                        "ON CONFLICT (customer_id, app_id, tenant, client_id) DO UPDATE SET ",
                        "mcp_url = EXCLUDED.mcp_url, secret_ciphertext = EXCLUDED.secret_ciphertext, ",
                        "secret_nonce = EXCLUDED.secret_nonce, ",
                        "secret_encrypted_data_key = EXCLUDED.secret_encrypted_data_key, ",
                        "secret_kms_key_id = EXCLUDED.secret_kms_key_id, ",
                        "secret_encryption_version = EXCLUDED.secret_encryption_version, ",
                        "updated_at = now()",
                    ))
                    .bind(state.customer_id).bind(&state.app_id).bind(tenant)
                    .bind(session_token).bind(&state.client_id)
                    .execute(&mut *self.transaction).await.map_err(storage)?;
                    sqlx::query("DELETE FROM tenant_client_setups WHERE session_token = $1")
                        .bind(session_token)
                        .execute(&mut *self.transaction)
                        .await
                        .map_err(storage)?;
                }
                let mcp_url: Option<String> = sqlx::query_scalar("SELECT mcp_url FROM tenant_clients WHERE customer_id = $1 AND app_id = $2 AND tenant = $3 AND client_id = $4")
                    .bind(state.customer_id).bind(&state.app_id).bind(tenant).bind(&state.client_id)
                    .fetch_optional(&mut *self.transaction).await.map_err(storage)?;
                // Without it the grant would be sent to the wrong server.
                Some(mcp_url.ok_or(Error::InvalidState)?)
            } else {
                None
            };
            sqlx::query("INSERT INTO connection_tenants (customer_id, external_user_id, app_id, tenant, mcp_url) VALUES ($1, $2, $3, $4, $5) ON CONFLICT (customer_id, external_user_id, app_id) DO UPDATE SET tenant = EXCLUDED.tenant, mcp_url = EXCLUDED.mcp_url, updated_at = now()")
                .bind(state.customer_id).bind(&state.user_id).bind(&state.app_id).bind(tenant).bind(mcp_url)
                .execute(&mut *self.transaction).await.map_err(storage)?;
        }
        if let Some(session_token) = &state.session_token {
            sqlx::query("UPDATE connect_sessions SET used_at = now() WHERE token = $1")
                .bind(session_token)
                .execute(&mut *self.transaction)
                .await
                .map_err(storage)?;
        }
        // A user who connects is active this month, whatever they do next.
        sqlx::query(super::account_store::ACTIVE_USER_SQL)
            .bind(state.customer_id)
            .bind(&state.user_id)
            .execute(&mut *self.transaction)
            .await
            .map_err(storage)?;
        Ok(())
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn save_vendor_account(&mut self, account: Option<&str>) -> Result<(), Error> {
        sqlx::query("UPDATE connections SET vendor_account = $2 WHERE id = $1")
            .bind(self.id)
            .bind(account)
            .execute(&mut *self.transaction)
            .await
            .map_err(storage)?;
        Ok(())
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn take_api_key(&mut self, session_token: &str) -> Result<Option<Envelope>, Error> {
        let row = sqlx::query_as::<_, SealedRow>(concat!(
            "DELETE FROM api_key_setups WHERE session_token = $1 RETURNING ciphertext, nonce, ",
            "encrypted_data_key, kms_key_id, encryption_version",
        ))
        .bind(session_token)
        .fetch_optional(&mut *self.transaction)
        .await
        .map_err(storage)?;
        Ok(row.map(Into::into))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn save_api_key(
        &mut self,
        state: &OAuthState,
        row_app_id: &str,
        connection_id: Uuid,
        envelope: &Envelope,
    ) -> Result<(), Error> {
        // A new row, not an update: the envelope is sealed for its new id.
        // The older key's grant goes with its row.
        sqlx::query("DELETE FROM connections WHERE customer_id = $1 AND external_user_id = $2 AND app_id = $3")
            .bind(state.customer_id).bind(&state.user_id).bind(row_app_id)
            .execute(&mut *self.transaction).await.map_err(storage)?;
        sqlx::query("INSERT INTO connections (id, customer_id, external_user_id, app_id, status, scopes, oauth_issuer) VALUES ($1, $2, $3, $4, 'active', '{}', $5)")
            .bind(connection_id).bind(state.customer_id).bind(&state.user_id).bind(row_app_id).bind(API_KEY_ISSUER)
            .execute(&mut *self.transaction).await.map_err(storage)?;
        sqlx::query("INSERT INTO grants (connection_id, ciphertext, nonce, encrypted_data_key, kms_key_id, encryption_version, access_token_expires_at) VALUES ($1, $2, $3, $4, $5, $6, NULL)")
            .bind(connection_id).bind(&envelope.ciphertext).bind(&envelope.nonce).bind(&envelope.encrypted_data_key)
            .bind(&envelope.kms_key_id).bind(envelope.encryption_version)
            .execute(&mut *self.transaction).await.map_err(storage)?;
        Ok(())
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn save_slack_bot(&mut self, bot: Option<&SealedSlackBot>) -> Result<(), Error> {
        let Some(bot) = bot else {
            sqlx::query("DELETE FROM slack_bots WHERE connection_id = $1")
                .bind(self.id)
                .execute(&mut *self.transaction)
                .await
                .map_err(storage)?;
            return Ok(());
        };
        let envelope = &bot.envelope;
        sqlx::query(concat!(
            "INSERT INTO slack_bots (connection_id, team_id, slack_user_id, ciphertext, nonce, ",
            "encrypted_data_key, kms_key_id, encryption_version) ",
            "VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ",
            "ON CONFLICT (connection_id) DO UPDATE SET team_id = EXCLUDED.team_id, ",
            "slack_user_id = EXCLUDED.slack_user_id, ciphertext = EXCLUDED.ciphertext, ",
            "nonce = EXCLUDED.nonce, encrypted_data_key = EXCLUDED.encrypted_data_key, ",
            "kms_key_id = EXCLUDED.kms_key_id, encryption_version = EXCLUDED.encryption_version, ",
            "updated_at = now()",
        ))
        .bind(self.id)
        .bind(&bot.team_id)
        .bind(&bot.slack_user_id)
        .bind(&envelope.ciphertext)
        .bind(&envelope.nonce)
        .bind(&envelope.encrypted_data_key)
        .bind(&envelope.kms_key_id)
        .bind(envelope.encryption_version)
        .execute(&mut *self.transaction)
        .await
        .map_err(storage)?;
        Ok(())
    }

    async fn commit(self: Box<Self>) -> Result<(), Error> {
        self.transaction.commit().await.map_err(storage)
    }
}

#[derive(sqlx::FromRow)]
struct SlackBotRow {
    connection_id: Uuid,
    team_id: String,
    slack_user_id: String,
    ciphertext: Vec<u8>,
    nonce: Vec<u8>,
    encrypted_data_key: Vec<u8>,
    kms_key_id: String,
    encryption_version: i16,
}

/// The grants a disconnect deletes, and who else may hold each one's vendor
/// grant. `client_shared`: the same user's live connection to another app on
/// the same OAuth client, which a revoke would kill at any vendor.
/// `account_shared`: anyone's live connection in the revocation group (`$4`,
/// the apps that revoke at the same endpoint) that is the same vendor user, or
/// a vendor user Connect doesn't know on either side. That one only matters
/// where a revoke kills the vendor user's whole grant: Slack's one token per
/// user, app and workspace (2026-11-18: a throwaway disconnect on dev revoked
/// connect@'s Slack grant on dev and prod), Google's whole project. Unknown
/// counts as the same: a grant left at the vendor costs less than a dead one.
const DELETED_GRANTS_SQL: &str = concat!(
    "SELECT g.connection_id, g.ciphertext, g.nonce, g.encrypted_data_key, g.kms_key_id, ",
    "g.encryption_version, g.access_token_expires_at, ",
    "EXISTS (SELECT 1 FROM connections other WHERE other.customer_id = c.customer_id ",
    "AND other.external_user_id = c.external_user_id AND other.app_id NOT IN ($3, $3 || ':api') ",
    "AND other.status = 'active' AND other.oauth_client_id = c.oauth_client_id) AS client_shared, ",
    "EXISTS (SELECT 1 FROM connections other WHERE other.status = 'active' ",
    "AND other.oauth_issuer IS DISTINCT FROM 'connect:api_key' ",
    "AND NOT (other.customer_id = c.customer_id AND other.external_user_id = c.external_user_id ",
    "AND other.app_id IN ($3, $3 || ':api')) ",
    "AND regexp_replace(other.app_id, ':api$', '') = ANY($4) ",
    "AND (c.vendor_account IS NULL OR other.vendor_account IS NULL ",
    "OR other.vendor_account = c.vendor_account)) AS account_shared, ",
    "c.oauth_issuer, c.oauth_client_id, c.oauth_registration_kind ",
    "FROM connections c JOIN grants g ON g.connection_id = c.id ",
    "WHERE c.customer_id = $1 AND c.external_user_id = $2 AND c.app_id IN ($3, $3 || ':api')",
);

#[derive(sqlx::FromRow)]
struct DeletedGrantRow {
    connection_id: Uuid,
    ciphertext: Vec<u8>,
    nonce: Vec<u8>,
    encrypted_data_key: Vec<u8>,
    kms_key_id: String,
    encryption_version: i16,
    access_token_expires_at: Option<DateTime<Utc>>,
    client_shared: bool,
    account_shared: bool,
    oauth_issuer: Option<String>,
    oauth_client_id: Option<String>,
    oauth_registration_kind: Option<String>,
}

#[async_trait::async_trait]
#[expect(
    clippy::disallowed_methods,
    reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
)]
impl OAuthRepository for PostgresRepository {
    async fn allowed_origins(&self, customer_id: Uuid) -> Result<Vec<String>, Error> {
        sqlx::query_scalar("SELECT allowed_redirect_origins FROM customers WHERE id = $1")
            .bind(customer_id)
            .fetch_one(&self.pool)
            .await
            .map_err(storage)
    }

    async fn self_serve(&self, customer_id: Uuid) -> Result<bool, Error> {
        sqlx::query_scalar("SELECT self_serve FROM customers WHERE id = $1")
            .bind(customer_id)
            .fetch_one(&self.pool)
            .await
            .map_err(storage)
    }

    async fn customer_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        client_id: Option<&str>,
    ) -> Result<Option<CustomerClientRecord>, Error> {
        let row = sqlx::query_as::<_, CustomerClientRow>(CUSTOMER_CLIENT)
            .bind(customer_id)
            .bind(app_id)
            .bind(client_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(storage)?;
        Ok(row.map(Into::into))
    }

    async fn customer_clients(
        &self,
        customer_id: Uuid,
    ) -> Result<Vec<(String, String, DateTime<Utc>)>, Error> {
        sqlx::query_as("SELECT app_id, client_id, created_at FROM customer_clients WHERE customer_id = $1 AND replaced_at IS NULL ORDER BY app_id")
            .bind(customer_id)
            .fetch_all(&self.pool)
            .await
            .map_err(storage)
    }

    async fn save_customer_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        client_id: &str,
        secret: &Envelope,
    ) -> Result<DateTime<Utc>, Error> {
        let mut transaction = self.pool.begin().await.map_err(storage)?;
        // Serializes concurrent replacements for the partial unique index.
        sqlx::query("SELECT id FROM customers WHERE id = $1 FOR UPDATE")
            .bind(customer_id)
            .fetch_one(&mut *transaction)
            .await
            .map_err(storage)?;
        sqlx::query("UPDATE customer_clients SET replaced_at = now() WHERE customer_id = $1 AND app_id = $2 AND replaced_at IS NULL")
            .bind(customer_id)
            .bind(app_id)
            .execute(&mut *transaction)
            .await
            .map_err(storage)?;
        let created_at = sqlx::query_scalar(concat!(
            "INSERT INTO customer_clients (customer_id, app_id, client_id, secret_ciphertext, ",
            "secret_nonce, secret_encrypted_data_key, secret_kms_key_id, ",
            "secret_encryption_version) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ",
            "ON CONFLICT (customer_id, app_id, client_id) DO UPDATE SET ",
            "secret_ciphertext = EXCLUDED.secret_ciphertext, secret_nonce = EXCLUDED.secret_nonce, ",
            "secret_encrypted_data_key = EXCLUDED.secret_encrypted_data_key, ",
            "secret_kms_key_id = EXCLUDED.secret_kms_key_id, ",
            "secret_encryption_version = EXCLUDED.secret_encryption_version, replaced_at = NULL ",
            "RETURNING created_at",
        ))
        .bind(customer_id)
        .bind(app_id)
        .bind(client_id)
        .bind(&secret.ciphertext)
        .bind(&secret.nonce)
        .bind(&secret.encrypted_data_key)
        .bind(&secret.kms_key_id)
        .bind(secret.encryption_version)
        .fetch_one(&mut *transaction)
        .await
        .map_err(storage)?;
        transaction.commit().await.map_err(storage)?;
        Ok(created_at)
    }

    async fn delete_customer_client(&self, customer_id: Uuid, app_id: &str) -> Result<(), Error> {
        sqlx::query("UPDATE customer_clients SET replaced_at = now() WHERE customer_id = $1 AND app_id = $2 AND replaced_at IS NULL")
            .bind(customer_id)
            .bind(app_id)
            .execute(&self.pool)
            .await
            .map_err(storage)?;
        Ok(())
    }

    async fn create_session(&self, session: &Session) -> Result<(), Error> {
        sqlx::query("DELETE FROM connect_sessions WHERE token IN (SELECT token FROM connect_sessions WHERE expires_at < now() - interval '1 day' ORDER BY expires_at LIMIT 100)")
            .execute(&self.pool).await.map_err(storage)?;
        sqlx::query("DELETE FROM oauth_states WHERE state IN (SELECT state FROM oauth_states WHERE expires_at < now() - interval '1 day' ORDER BY expires_at LIMIT 100)")
            .execute(&self.pool).await.map_err(storage)?;
        sqlx::query("INSERT INTO connect_sessions (token, customer_id, external_user_id, app_id, redirect_url, expires_at, session_traceparent) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(&session.token).bind(session.customer_id).bind(&session.user_id).bind(&session.app_id).bind(&session.redirect_url).bind(session.expires_at).bind(&session.traceparent)
            .execute(&self.pool).await.map_err(storage)?;
        Ok(())
    }

    async fn get_session(&self, token: &str) -> Result<Option<Session>, Error> {
        let row = sqlx::query_as::<_, SessionRow>("SELECT token, customer_id, external_user_id, app_id, redirect_url, expires_at, session_traceparent, tenant FROM connect_sessions WHERE token = $1 AND expires_at > now() AND used_at IS NULL")
            .bind(token).fetch_optional(&self.pool).await.map_err(storage)?;
        Ok(row.map(Into::into))
    }

    async fn save_session_tenant(&self, token: &str, tenant: &str) -> Result<(), Error> {
        let result = sqlx::query("UPDATE connect_sessions SET tenant = $2 WHERE token = $1 AND expires_at > now() AND used_at IS NULL")
            .bind(token).bind(tenant).execute(&self.pool).await.map_err(storage)?;
        if result.rows_affected() == 0 {
            return Err(Error::InvalidState);
        }
        // A client entered for the account typed before isn't this one's.
        sqlx::query("DELETE FROM tenant_client_setups WHERE session_token = $1")
            .bind(token)
            .execute(&self.pool)
            .await
            .map_err(storage)?;
        Ok(())
    }

    async fn connection_active_since(&self, state: &OAuthState) -> Result<bool, Error> {
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM connections WHERE customer_id = $1 AND external_user_id = $2 AND app_id = $3 AND status = 'active' AND updated_at >= $4)")
            .bind(state.customer_id).bind(&state.user_id).bind(&state.app_id).bind(state.created_at)
            .fetch_one(&self.pool).await.map_err(storage)
    }

    async fn save_state(&self, state: &OAuthState) -> Result<(), Error> {
        sqlx::query("INSERT INTO oauth_states (state, customer_id, external_user_id, app_id, redirect_url, client_id, issuer, registration_kind, verifier_ciphertext, verifier_nonce, verifier_encrypted_data_key, verifier_kms_key_id, verifier_encryption_version, expires_at, authorize_traceparent, tenant, session_token, created_at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)")
            .bind(&state.state).bind(state.customer_id).bind(&state.user_id).bind(&state.app_id).bind(&state.redirect_url).bind(&state.client_id)
            .bind(&state.issuer).bind(registration_name(state.kind)).bind(&state.verifier.ciphertext).bind(&state.verifier.nonce)
            .bind(&state.verifier.encrypted_data_key).bind(&state.verifier.kms_key_id).bind(state.verifier.encryption_version).bind(state.expires_at).bind(&state.traceparent).bind(&state.tenant).bind(&state.session_token).bind(state.created_at)
            .execute(&self.pool).await.map_err(storage)?;
        Ok(())
    }

    async fn take_state(&self, state: &str) -> Result<Option<TakenState>, Error> {
        let update = format!(
            "UPDATE oauth_states SET consumed_at = now() WHERE state = $1 AND consumed_at IS NULL AND expires_at > now() RETURNING {STATE_COLUMNS}"
        );
        if let Some(row) = sqlx::query_as::<_, StateRow>(&update)
            .bind(state)
            .fetch_optional(&self.pool)
            .await
            .map_err(storage)?
        {
            return Ok(Some(TakenState::Valid(row.try_into()?)));
        }
        let select = format!("SELECT {STATE_COLUMNS} FROM oauth_states WHERE state = $1");
        let row = sqlx::query_as::<_, StateRow>(&select)
            .bind(state)
            .fetch_optional(&self.pool)
            .await
            .map_err(storage)?;
        row.map(|row| {
            let reused = row.consumed_at.is_some();
            let state = row.try_into()?;
            Ok(if reused {
                TakenState::Reused(state)
            } else {
                TakenState::Expired(state)
            })
        })
        .transpose()
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn customer_app(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<CustomerAppRecord>, Error> {
        let row = sqlx::query_as::<_, CustomerAppRow>(concat!(
            "SELECT client_id, secret_ciphertext, secret_nonce, secret_encrypted_data_key, ",
            "secret_kms_key_id, secret_encryption_version FROM customer_app_clients ",
            "WHERE customer_id = $1 AND external_user_id = $2 AND app_id = $3",
        ))
        .bind(customer_id)
        .bind(user_id)
        .bind(app_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)?;
        Ok(row.map(|row| CustomerAppRecord {
            secret: row.envelope(),
            client_id: row.client_id,
        }))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn customer_app_secret(
        &self,
        app_id: &str,
        client_id: &str,
    ) -> Result<Option<Envelope>, Error> {
        let row = sqlx::query_as::<_, CustomerAppRow>(concat!(
            "SELECT client_id, secret_ciphertext, secret_nonce, secret_encrypted_data_key, ",
            "secret_kms_key_id, secret_encryption_version FROM customer_app_clients ",
            "WHERE app_id = $1 AND client_id = $2 ORDER BY updated_at DESC LIMIT 1",
        ))
        .bind(app_id)
        .bind(client_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)?;
        Ok(row.map(|row| row.envelope()))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn save_customer_app(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        record: &CustomerAppRecord,
    ) -> Result<(), Error> {
        sqlx::query(concat!(
            "INSERT INTO customer_app_clients (customer_id, external_user_id, app_id, client_id, ",
            "secret_ciphertext, secret_nonce, secret_encrypted_data_key, secret_kms_key_id, ",
            "secret_encryption_version) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) ",
            "ON CONFLICT (customer_id, external_user_id, app_id) DO UPDATE SET ",
            "client_id = EXCLUDED.client_id, secret_ciphertext = EXCLUDED.secret_ciphertext, ",
            "secret_nonce = EXCLUDED.secret_nonce, ",
            "secret_encrypted_data_key = EXCLUDED.secret_encrypted_data_key, ",
            "secret_kms_key_id = EXCLUDED.secret_kms_key_id, ",
            "secret_encryption_version = EXCLUDED.secret_encryption_version, updated_at = now()",
        ))
        .bind(customer_id)
        .bind(user_id)
        .bind(app_id)
        .bind(&record.client_id)
        .bind(&record.secret.ciphertext)
        .bind(&record.secret.nonce)
        .bind(&record.secret.encrypted_data_key)
        .bind(&record.secret.kms_key_id)
        .bind(record.secret.encryption_version)
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        Ok(())
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn tenant(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<ConnectedTenant>, Error> {
        let row = sqlx::query_as::<_, (String, Option<String>)>(CONNECTED_TENANT)
            .bind(customer_id)
            .bind(user_id)
            .bind(app_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(storage)?;
        Ok(row.map(|(tenant, mcp_url)| ConnectedTenant { tenant, mcp_url }))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn tenant_client(
        &self,
        customer_id: Uuid,
        app_id: &str,
        tenant: &str,
        client_id: Option<&str>,
    ) -> Result<Option<TenantClientRecord>, Error> {
        let row = sqlx::query_as::<_, TenantClientRow>(TENANT_CLIENT)
            .bind(customer_id)
            .bind(app_id)
            .bind(tenant)
            .bind(client_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(storage)?;
        Ok(row.map(Into::into))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn tenant_client_setup(&self, token: &str) -> Result<Option<TenantClientRecord>, Error> {
        let row = sqlx::query_as::<_, TenantClientRow>(concat!(
            "SELECT client_id, mcp_url, secret_ciphertext, secret_nonce, ",
            "secret_encrypted_data_key, secret_kms_key_id, secret_encryption_version ",
            "FROM tenant_client_setups WHERE session_token = $1",
        ))
        .bind(token)
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)?;
        Ok(row.map(Into::into))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn save_tenant_client_setup(
        &self,
        token: &str,
        record: &TenantClientRecord,
    ) -> Result<(), Error> {
        sqlx::query(concat!(
            "INSERT INTO tenant_client_setups (session_token, client_id, mcp_url, ",
            "secret_ciphertext, secret_nonce, secret_encrypted_data_key, secret_kms_key_id, ",
            "secret_encryption_version) VALUES ($1, $2, $3, $4, $5, $6, $7, $8) ",
            "ON CONFLICT (session_token) DO UPDATE SET client_id = EXCLUDED.client_id, ",
            "mcp_url = EXCLUDED.mcp_url, secret_ciphertext = EXCLUDED.secret_ciphertext, ",
            "secret_nonce = EXCLUDED.secret_nonce, ",
            "secret_encrypted_data_key = EXCLUDED.secret_encrypted_data_key, ",
            "secret_kms_key_id = EXCLUDED.secret_kms_key_id, ",
            "secret_encryption_version = EXCLUDED.secret_encryption_version",
        ))
        .bind(token)
        .bind(&record.client_id)
        .bind(&record.mcp_url)
        .bind(&record.secret.ciphertext)
        .bind(&record.secret.nonce)
        .bind(&record.secret.encrypted_data_key)
        .bind(&record.secret.kms_key_id)
        .bind(record.secret.encryption_version)
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        Ok(())
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn api_key_setup(&self, token: &str) -> Result<Option<Envelope>, Error> {
        let row = sqlx::query_as::<_, SealedRow>(concat!(
            "SELECT ciphertext, nonce, encrypted_data_key, kms_key_id, encryption_version ",
            "FROM api_key_setups WHERE session_token = $1",
        ))
        .bind(token)
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)?;
        Ok(row.map(Into::into))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect's own database uses runtime-checked queries per connect/docs/decisions.md"
    )]
    async fn save_api_key_setup(&self, token: &str, envelope: &Envelope) -> Result<(), Error> {
        let result = sqlx::query(concat!(
            "INSERT INTO api_key_setups (session_token, ciphertext, nonce, encrypted_data_key, ",
            "kms_key_id, encryption_version) SELECT token, $2, $3, $4, $5, $6 ",
            "FROM connect_sessions WHERE token = $1 AND expires_at > now() AND used_at IS NULL ",
            "ON CONFLICT (session_token) DO UPDATE SET ciphertext = EXCLUDED.ciphertext, ",
            "nonce = EXCLUDED.nonce, encrypted_data_key = EXCLUDED.encrypted_data_key, ",
            "kms_key_id = EXCLUDED.kms_key_id, encryption_version = EXCLUDED.encryption_version",
        ))
        .bind(token)
        .bind(&envelope.ciphertext)
        .bind(&envelope.nonce)
        .bind(&envelope.encrypted_data_key)
        .bind(&envelope.kms_key_id)
        .bind(envelope.encryption_version)
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        if result.rows_affected() == 0 {
            return Err(Error::InvalidState);
        }
        Ok(())
    }

    async fn get_client(
        &self,
        issuer: &str,
        client_id: &str,
    ) -> Result<Option<(String, OAuthClientRecord)>, Error> {
        let row = sqlx::query_as::<_, ClientRow>(&client_by_id())
            .bind(issuer)
            .bind(client_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(storage)?;
        row.map(|row| {
            let redirect_uri = row.redirect_uri.clone();
            client_record(row).map(|record| (redirect_uri, record))
        })
        .transpose()
    }

    async fn lock_client(
        &self,
        issuer: &str,
        redirect_uri: &str,
        scopes: &str,
    ) -> Result<Box<dyn LockedClient>, Error> {
        let mut transaction = self.pool.begin().await.map_err(storage)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!(
                "{}:{issuer}{}:{redirect_uri}{scopes}",
                issuer.len(),
                redirect_uri.len()
            ))
            .execute(&mut *transaction)
            .await
            .map_err(storage)?;
        Ok(Box::new(ClientLock {
            transaction,
            issuer: issuer.into(),
            redirect_uri: redirect_uri.into(),
            scopes: scopes.into(),
        }))
    }

    async fn lock_connection(
        &self,
        state: &OAuthState,
    ) -> Result<Box<dyn PendingConnection>, Error> {
        let mut transaction = self.pool.begin().await.map_err(storage)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!(
                "{}:{}:{}:{}{}",
                state.customer_id,
                state.user_id.len(),
                state.user_id,
                state.app_id.len(),
                state.app_id
            ))
            .execute(&mut *transaction)
            .await
            .map_err(storage)?;
        let id = sqlx::query_scalar::<_, Uuid>("SELECT id FROM connections WHERE customer_id = $1 AND external_user_id = $2 AND app_id = $3")
            .bind(state.customer_id).bind(&state.user_id).bind(&state.app_id)
            .fetch_optional(&mut *transaction).await.map_err(storage)?.unwrap_or_else(Uuid::now_v7);
        Ok(Box::new(ConnectionLock { transaction, id }))
    }

    async fn grants_due_refresh(
        &self,
        now: DateTime<Utc>,
        limit: i64,
    ) -> Result<Vec<DueGrant>, Error> {
        let rows = sqlx::query_as::<_, (Uuid, String, String)>("SELECT c.customer_id, c.external_user_id, c.app_id FROM grants g JOIN connections c ON c.id = g.connection_id WHERE g.refresh_by <= $1 AND c.status = 'active' ORDER BY g.refresh_by LIMIT $2")
            .bind(now).bind(limit).fetch_all(&self.pool).await.map_err(storage)?;
        Ok(rows
            .into_iter()
            .map(|(customer_id, user_id, app_id)| DueGrant {
                customer_id,
                user_id,
                app_id,
            })
            .collect())
    }

    async fn lock_grant(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<Box<dyn LockedGrant>>, Error> {
        let mut transaction = self.pool.begin().await.map_err(storage)?;
        let row = sqlx::query_as::<_, LockedGrantRow>("SELECT g.connection_id, g.ciphertext, g.nonce, g.encrypted_data_key, g.kms_key_id, g.encryption_version, g.access_token_expires_at, g.refresh_by, c.oauth_issuer, c.oauth_client_id, c.oauth_registration_kind, c.status, c.scopes FROM connections c JOIN grants g ON g.connection_id = c.id WHERE c.customer_id = $1 AND c.external_user_id = $2 AND c.app_id = $3 FOR UPDATE OF c, g")
            .bind(customer_id).bind(user_id).bind(app_id).fetch_optional(&mut *transaction).await.map_err(storage)?;
        row.map(|row| {
            Ok(Box::new(GrantLock {
                transaction,
                record: LockedGrantRecord {
                    stored: StoredGrant {
                        connection_id: row.connection_id,
                        envelope: Envelope {
                            ciphertext: row.ciphertext,
                            nonce: row.nonce,
                            encrypted_data_key: row.encrypted_data_key,
                            kms_key_id: row.kms_key_id,
                            encryption_version: row.encryption_version,
                            access_token_expires_at: row.access_token_expires_at,
                            refresh_by: row.refresh_by,
                        },
                    },
                    needs_reauth: row.status == "needs_reauth",
                    scopes: row.scopes,
                    issuer: row.oauth_issuer,
                    client_id: row.oauth_client_id,
                    kind: row
                        .oauth_registration_kind
                        .as_deref()
                        .map(parse_kind)
                        .transpose()?,
                },
            }) as Box<dyn LockedGrant>)
        })
        .transpose()
    }

    async fn set_redirect_origins(
        &self,
        customer_id: Uuid,
        origins: &[String],
    ) -> Result<bool, Error> {
        let result =
            sqlx::query("UPDATE customers SET allowed_redirect_origins = $2 WHERE id = $1")
                .bind(customer_id)
                .bind(origins)
                .execute(&self.pool)
                .await
                .map_err(storage)?;
        Ok(result.rows_affected() == 1)
    }

    async fn delete_connection(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        group: &[String],
    ) -> Result<Option<Vec<DeletedGrant>>, Error> {
        let mut transaction = self.pool.begin().await.map_err(storage)?;
        // Every row of the user's, so a disconnect of another app on the same
        // client waits here, then reads what this one left.
        sqlx::query("SELECT id FROM connections WHERE customer_id = $1 AND external_user_id = $2 ORDER BY id FOR UPDATE")
            .bind(customer_id).bind(user_id).fetch_all(&mut *transaction).await.map_err(storage)?;
        let rows = sqlx::query_as::<_, DeletedGrantRow>(DELETED_GRANTS_SQL)
            .bind(customer_id)
            .bind(user_id)
            .bind(app_id)
            .bind(group)
            .fetch_all(&mut *transaction)
            .await
            .map_err(storage)?;
        let result = sqlx::query("DELETE FROM connections WHERE customer_id = $1 AND external_user_id = $2 AND app_id IN ($3, $3 || ':api')")
            .bind(customer_id).bind(user_id).bind(app_id).execute(&mut *transaction).await.map_err(storage)?;
        if result.rows_affected() == 0 {
            transaction.rollback().await.map_err(storage)?;
            return Ok(None);
        }
        // The rest of what the user left with this app goes too, as the
        // privacy policy says: the vendor account they named, their own
        // vendor app, and their connect sessions and consent states, live or
        // expired. Monthly usage rows stay: they are the customer's bill.
        for table in [
            "connection_tenants",
            "customer_app_clients",
            "oauth_states",
            "connect_sessions",
        ] {
            sqlx::query(&format!("DELETE FROM {table} WHERE customer_id = $1 AND external_user_id = $2 AND app_id IN ($3, $3 || ':api')"))
                .bind(customer_id).bind(user_id).bind(app_id).execute(&mut *transaction).await.map_err(storage)?;
        }
        transaction.commit().await.map_err(storage)?;
        Ok(Some(
            rows.into_iter()
                .map(|row| DeletedGrant {
                    connection_id: row.connection_id,
                    envelope: Envelope {
                        ciphertext: row.ciphertext,
                        nonce: row.nonce,
                        encrypted_data_key: row.encrypted_data_key,
                        kms_key_id: row.kms_key_id,
                        encryption_version: row.encryption_version,
                        access_token_expires_at: row.access_token_expires_at,
                        refresh_by: None,
                    },
                    client_shared: row.client_shared,
                    account_shared: row.account_shared,
                    issuer: row.oauth_issuer,
                    client_id: row.oauth_client_id,
                    // The connection is already gone: an unreadable kind
                    // costs only the revocation's client.
                    kind: row
                        .oauth_registration_kind
                        .as_deref()
                        .and_then(|kind| parse_kind(kind).ok()),
                })
                .collect(),
        ))
    }

    async fn slack_bot(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
    ) -> Result<Option<SealedSlackBot>, Error> {
        let row = sqlx::query_as::<_, SlackBotRow>(concat!(
            "SELECT b.connection_id, b.team_id, b.slack_user_id, b.ciphertext, b.nonce, ",
            "b.encrypted_data_key, b.kms_key_id, b.encryption_version ",
            "FROM slack_bots b JOIN connections c ON c.id = b.connection_id ",
            "WHERE c.customer_id = $1 AND c.external_user_id = $2 AND c.app_id = $3",
        ))
        .bind(customer_id)
        .bind(user_id)
        .bind(app_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(storage)?;
        Ok(row.map(|row| SealedSlackBot {
            connection_id: row.connection_id,
            team_id: row.team_id,
            slack_user_id: row.slack_user_id,
            envelope: Envelope {
                ciphertext: row.ciphertext,
                nonce: row.nonce,
                encrypted_data_key: row.encrypted_data_key,
                kms_key_id: row.kms_key_id,
                encryption_version: row.encryption_version,
                access_token_expires_at: None,
                refresh_by: None,
            },
        }))
    }

    async fn delete_slack_bot(&self, connection_id: Uuid) -> Result<(), Error> {
        sqlx::query("DELETE FROM slack_bots WHERE connection_id = $1")
            .bind(connection_id)
            .execute(&self.pool)
            .await
            .map_err(storage)?;
        Ok(())
    }

    async fn replace_account_connections(
        &self,
        connection_id: Uuid,
        reason: &str,
    ) -> Result<u64, Error> {
        let result = sqlx::query(concat!(
            "UPDATE connections other SET status = 'needs_reauth', reauth_reason = $2, ",
            "updated_at = now() FROM connections c WHERE c.id = $1 ",
            "AND c.vendor_account IS NOT NULL AND other.id <> c.id ",
            "AND other.customer_id = c.customer_id AND other.app_id = c.app_id ",
            "AND other.vendor_account = c.vendor_account AND other.status = 'active' ",
            "AND other.oauth_issuer = c.oauth_issuer ",
            "AND other.oauth_client_id = c.oauth_client_id",
        ))
        .bind(connection_id)
        .bind(reason)
        .execute(&self.pool)
        .await
        .map_err(storage)?;
        Ok(result.rows_affected())
    }

    async fn record_funnel(&self, event: &FunnelEvent<'_>) -> Result<(), Error> {
        self.insert_funnel_event(event).await
    }

    async fn record_first_tool_call(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        detail: &str,
    ) -> Result<(), Error> {
        self.insert_first_tool_call(customer_id, user_id, app_id, detail)
            .await
    }

    async fn funnel_rows(
        &self,
        app_id: &str,
        customer_id: Option<Uuid>,
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    ) -> Result<Vec<FunnelRow>, Error> {
        self.select_funnel_rows(app_id, customer_id, from, to).await
    }
}
