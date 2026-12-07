//! [`OldStore`] on Macro Connect's Postgres (a snapshot copy, opened
//! read-only by the binary).
#![expect(
    clippy::disallowed_methods,
    reason = "runtime queries: Connect's database isn't macrodb, so the workspace's offline \
              query cache can't check them; the crate's Postgres test runs each one"
)]

#[cfg(test)]
mod test;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use macro_kms::KmsCiphertext;
use sqlx::PgPool;
use uuid::Uuid;

use crate::old::{OldConnection, OldDcrClient, OldEnvelope, OldGrant, OldStore, SourceError};

/// Connect's database.
#[derive(Clone)]
pub struct PgOldStore {
    pool: PgPool,
}

impl PgOldStore {
    /// Reads through `pool`; the binary opens it with
    /// `default_transaction_read_only`.
    pub fn new(pool: PgPool) -> Self {
        PgOldStore { pool }
    }
}

#[derive(sqlx::FromRow)]
struct ConnectionRow {
    id: Uuid,
    customer_id: Uuid,
    external_user_id: String,
    app_id: String,
    status: String,
    scopes: Vec<String>,
    oauth_issuer: Option<String>,
    oauth_client_id: Option<String>,
    oauth_registration_kind: Option<String>,
    vendor_account: Option<String>,
    tenant: Option<String>,
    tenant_mcp_url: Option<String>,
    ciphertext: Option<Vec<u8>>,
    nonce: Option<Vec<u8>>,
    encrypted_data_key: Option<KmsCiphertext>,
    kms_key_id: Option<String>,
    encryption_version: Option<i16>,
    access_token_expires_at: Option<DateTime<Utc>>,
    refresh_by: Option<DateTime<Utc>>,
}

#[derive(sqlx::FromRow)]
struct ClientRow {
    issuer: String,
    redirect_uri: String,
    client_id: String,
    replaced: bool,
    secret_ciphertext: Option<Vec<u8>>,
    secret_nonce: Option<Vec<u8>>,
    secret_encrypted_data_key: Option<KmsCiphertext>,
    secret_kms_key_id: Option<String>,
    secret_encryption_version: Option<i16>,
}

fn envelope(
    ciphertext: Option<Vec<u8>>,
    nonce: Option<Vec<u8>>,
    encrypted_data_key: Option<KmsCiphertext>,
    kms_key_id: Option<String>,
    encryption_version: Option<i16>,
) -> Option<OldEnvelope> {
    Some(OldEnvelope {
        ciphertext: ciphertext?,
        nonce: nonce?,
        encrypted_data_key: encrypted_data_key?,
        kms_key_id: kms_key_id?,
        encryption_version: encryption_version?,
    })
}

fn failed(e: sqlx::Error) -> SourceError {
    SourceError::Internal(rootcause::Report::new(e).into_dynamic())
}

#[async_trait]
impl OldStore for PgOldStore {
    #[tracing::instrument(name = "connector.migrate.read_connections", skip_all, fields(rows = tracing::field::Empty))]
    async fn connections(&self, customer: Uuid) -> Result<Vec<OldConnection>, SourceError> {
        let rows: Vec<ConnectionRow> = sqlx::query_as(
            "SELECT c.id, c.customer_id, c.external_user_id, c.app_id, c.status, c.scopes, \
                    c.oauth_issuer, c.oauth_client_id, c.oauth_registration_kind, \
                    c.vendor_account, t.tenant, t.mcp_url AS tenant_mcp_url, \
                    g.ciphertext, g.nonce, g.encrypted_data_key, g.kms_key_id, \
                    g.encryption_version, g.access_token_expires_at, g.refresh_by \
             FROM connections c \
             LEFT JOIN grants g ON g.connection_id = c.id \
             LEFT JOIN connection_tenants t ON t.customer_id = c.customer_id \
                  AND t.external_user_id = c.external_user_id AND t.app_id = c.app_id \
             WHERE c.customer_id = $1 \
             ORDER BY c.created_at, c.id",
        )
        .bind(customer)
        .fetch_all(&self.pool)
        .await
        .map_err(failed)?;
        tracing::Span::current().record("rows", rows.len());
        Ok(rows
            .into_iter()
            .map(|r| {
                let grant = envelope(
                    r.ciphertext,
                    r.nonce,
                    r.encrypted_data_key,
                    r.kms_key_id,
                    r.encryption_version,
                )
                .map(|envelope| OldGrant {
                    envelope,
                    access_token_expires_at: r.access_token_expires_at,
                    refresh_by: r.refresh_by,
                });
                OldConnection {
                    id: r.id,
                    customer_id: r.customer_id,
                    external_user_id: r.external_user_id,
                    app_id: r.app_id,
                    status: r.status,
                    scopes: r.scopes,
                    oauth_issuer: r.oauth_issuer,
                    oauth_client_id: r.oauth_client_id,
                    oauth_registration_kind: r.oauth_registration_kind,
                    vendor_account: r.vendor_account,
                    tenant: r.tenant,
                    tenant_mcp_url: r.tenant_mcp_url,
                    grant,
                }
            })
            .collect())
    }

    #[tracing::instrument(name = "connector.migrate.read_dcr_clients", skip_all, fields(rows = tracing::field::Empty))]
    async fn dcr_clients(&self) -> Result<Vec<OldDcrClient>, SourceError> {
        let rows: Vec<ClientRow> = sqlx::query_as(
            "SELECT issuer, redirect_uri, client_id, replaced_at IS NOT NULL AS replaced, \
                    secret_ciphertext, secret_nonce, secret_encrypted_data_key, \
                    secret_kms_key_id, secret_encryption_version \
             FROM oauth_clients \
             ORDER BY issuer, client_id, replaced_at NULLS FIRST",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(failed)?;
        tracing::Span::current().record("rows", rows.len());
        Ok(rows
            .into_iter()
            .map(|r| OldDcrClient {
                issuer: r.issuer,
                redirect_uri: r.redirect_uri,
                client_id: r.client_id,
                replaced: r.replaced,
                secret: envelope(
                    r.secret_ciphertext,
                    r.secret_nonce,
                    r.secret_encrypted_data_key,
                    r.secret_kms_key_id,
                    r.secret_encryption_version,
                ),
            })
            .collect())
    }
}
