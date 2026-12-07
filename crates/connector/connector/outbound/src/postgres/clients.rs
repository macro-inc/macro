//! `ClientRegistry` on the `oauth_clients` table. A DCR client's secret is
//! sealed here, with the issuer and client ID as associated data.
#![expect(
    clippy::disallowed_methods,
    reason = "runtime queries: the connector database isn't macrodb, so the workspace's \
              offline query cache can't check them; the contract suite runs each one"
)]

use std::future::Future;
use std::sync::Arc;

use async_trait::async_trait;
use connector_core::model::{ClientAuth, ClientId, OAuthClient, Result, Secret};
use connector_core::ports::outbound::ClientRegistry;
use sqlx::PgPool;
use url::Url;

use super::{corrupt, db_error};
use crate::seal::Sealer;

const BASIC: &str = "basic";
const POST: &str = "post";
const NONE: &str = "none";

/// Associated data for a client's sealed secret. A URL never holds a raw
/// newline, so the two parts can't run together.
pub(crate) fn secret_aad(issuer: &Url, id: &ClientId) -> Vec<u8> {
    [
        b"connector/client-secret/v1:".as_slice(),
        issuer.as_str().as_bytes(),
        b"\n",
        id.0.as_bytes(),
    ]
    .concat()
}

fn auth_to_db(auth: ClientAuth) -> &'static str {
    match auth {
        ClientAuth::Basic => BASIC,
        ClientAuth::Post => POST,
        ClientAuth::None => NONE,
    }
}

fn auth_from_db(op: &'static str, s: &str) -> Result<ClientAuth> {
    match s {
        BASIC => Ok(ClientAuth::Basic),
        POST => Ok(ClientAuth::Post),
        NONE => Ok(ClientAuth::None),
        _ => Err(corrupt(op, "auth")),
    }
}

/// Dynamically registered OAuth clients in Postgres, keyed by issuer, every
/// one ever registered kept (replaced clients still back live grants).
#[derive(Clone)]
pub struct PgClientRegistry {
    pool: PgPool,
    sealer: Arc<dyn Sealer>,
}

#[derive(sqlx::FromRow)]
struct ClientRow {
    client_id: String,
    secret: Option<Vec<u8>>,
    auth: String,
}

impl PgClientRegistry {
    /// A registry on the connector database (migrated with [`super::MIGRATOR`]).
    pub fn new(pool: PgPool, sealer: Arc<dyn Sealer>) -> Self {
        Self { pool, sealer }
    }

    /// Make `client` current at `issuer`, keeping every earlier client
    /// readable with `get`. Outside the port: for an operator's
    /// re-registration (a client secret that expired) and for tests.
    pub fn replace<'a>(
        &'a self,
        issuer: &'a Url,
        client: OAuthClient,
    ) -> impl Future<Output = Result<()>> + Send + 'a {
        self.replace_inner(issuer, client)
    }

    #[tracing::instrument(name = "connector.clients.replace", skip_all, fields(issuer = %issuer, client_id = %client.id.0), err)]
    async fn replace_inner(&self, issuer: &Url, client: OAuthClient) -> Result<()> {
        const OP: &str = "clients.replace";
        let secret = self.seal_secret(issuer, &client).await?;
        let mut tx = self.pool.begin().await.map_err(|e| db_error(OP, e))?;
        sqlx::query("UPDATE oauth_clients SET current = false WHERE issuer = $1 AND current")
            .bind(issuer.as_str())
            .execute(&mut *tx)
            .await
            .map_err(|e| db_error(OP, e))?;
        sqlx::query(
            "INSERT INTO oauth_clients (issuer, client_id, secret, auth, current) \
             VALUES ($1, $2, $3, $4, true) \
             ON CONFLICT (issuer, client_id) DO UPDATE SET \
               secret = EXCLUDED.secret, auth = EXCLUDED.auth, current = true",
        )
        .bind(issuer.as_str())
        .bind(&client.id.0)
        .bind(secret)
        .bind(auth_to_db(client.auth))
        .execute(&mut *tx)
        .await
        .map_err(|e| db_error(OP, e))?;
        tx.commit().await.map_err(|e| db_error(OP, e))
    }

    /// Store `client` at `issuer` without making it current: readable with
    /// `get`, never returned by `current`. A client already stored under the
    /// same ID is left as it is. Outside the port: for the grant migration,
    /// which carries replaced registrations (and per-customer ones new
    /// consents don't use) that still back live grants.
    pub fn add_replaced<'a>(
        &'a self,
        issuer: &'a Url,
        client: OAuthClient,
    ) -> impl Future<Output = Result<()>> + Send + 'a {
        self.add_replaced_inner(issuer, client)
    }

    #[tracing::instrument(name = "connector.clients.add_replaced", skip_all, fields(issuer = %issuer, client_id = %client.id.0, added = tracing::field::Empty), err)]
    async fn add_replaced_inner(&self, issuer: &Url, client: OAuthClient) -> Result<()> {
        const OP: &str = "clients.add_replaced";
        let secret = self.seal_secret(issuer, &client).await?;
        let added = sqlx::query(
            "INSERT INTO oauth_clients (issuer, client_id, secret, auth, current) \
             VALUES ($1, $2, $3, $4, false) \
             ON CONFLICT (issuer, client_id) DO NOTHING",
        )
        .bind(issuer.as_str())
        .bind(&client.id.0)
        .bind(secret)
        .bind(auth_to_db(client.auth))
        .execute(&self.pool)
        .await
        .map_err(|e| db_error(OP, e))?
        .rows_affected()
            == 1;
        tracing::Span::current().record("added", added);
        Ok(())
    }

    async fn seal_secret(&self, issuer: &Url, client: &OAuthClient) -> Result<Option<Vec<u8>>> {
        match &client.secret {
            Some(secret) => Ok(Some(
                self.sealer
                    .seal(&secret_aad(issuer, &client.id), secret.0.as_bytes())
                    .await?,
            )),
            None => Ok(None),
        }
    }

    async fn open(&self, op: &'static str, issuer: &Url, row: ClientRow) -> Result<OAuthClient> {
        let id = ClientId(row.client_id);
        let secret = match row.secret {
            Some(sealed) => {
                let plain = self.sealer.open(&secret_aad(issuer, &id), &sealed).await?;
                Some(Secret(
                    String::from_utf8(plain).map_err(|_| corrupt(op, "secret"))?,
                ))
            }
            None => None,
        };
        Ok(OAuthClient {
            auth: auth_from_db(op, &row.auth)?,
            id,
            secret,
        })
    }

    async fn current_row(&self, op: &'static str, issuer: &Url) -> Result<Option<ClientRow>> {
        sqlx::query_as(
            "SELECT client_id, secret, auth FROM oauth_clients WHERE issuer = $1 AND current",
        )
        .bind(issuer.as_str())
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| db_error(op, e))
    }
}

#[async_trait]
impl ClientRegistry for PgClientRegistry {
    #[tracing::instrument(name = "connector.clients.current", skip_all, fields(issuer = %issuer), err)]
    async fn current(&self, issuer: &Url) -> Result<Option<OAuthClient>> {
        const OP: &str = "clients.current";
        match self.current_row(OP, issuer).await? {
            Some(row) => Ok(Some(self.open(OP, issuer, row).await?)),
            None => Ok(None),
        }
    }

    #[tracing::instrument(name = "connector.clients.get", skip_all, fields(issuer = %issuer, client_id = %id.0), err)]
    async fn get(&self, issuer: &Url, id: &ClientId) -> Result<Option<OAuthClient>> {
        const OP: &str = "clients.get";
        let row: Option<ClientRow> = sqlx::query_as(
            "SELECT client_id, secret, auth FROM oauth_clients \
             WHERE issuer = $1 AND client_id = $2",
        )
        .bind(issuer.as_str())
        .bind(&id.0)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| db_error(OP, e))?;
        match row {
            Some(row) => Ok(Some(self.open(OP, issuer, row).await?)),
            None => Ok(None),
        }
    }

    #[tracing::instrument(
        name = "connector.clients.put_if_absent",
        skip_all,
        fields(issuer = %issuer, client_id = %client.id.0, won = tracing::field::Empty),
        err
    )]
    async fn put_if_absent(&self, issuer: &Url, client: OAuthClient) -> Result<OAuthClient> {
        const OP: &str = "clients.put_if_absent";
        let secret = self.seal_secret(issuer, &client).await?;
        // A concurrent put conflicts on `oauth_clients_current`; DO NOTHING
        // waits for the other insert to commit, so the read below sees it.
        let inserted = sqlx::query(
            "INSERT INTO oauth_clients (issuer, client_id, secret, auth, current) \
             VALUES ($1, $2, $3, $4, true) ON CONFLICT DO NOTHING",
        )
        .bind(issuer.as_str())
        .bind(&client.id.0)
        .bind(secret)
        .bind(auth_to_db(client.auth))
        .execute(&self.pool)
        .await
        .map_err(|e| db_error(OP, e))?
        .rows_affected()
            == 1;
        tracing::Span::current().record("won", inserted);
        if inserted {
            return Ok(client);
        }
        match self.current_row(OP, issuer).await? {
            Some(row) => self.open(OP, issuer, row).await,
            // The insert clashed with a replaced client of the same ID and
            // nothing is current: shouldn't happen (a replacement always
            // leaves one current), and isn't safe to guess past.
            None => Err(corrupt(OP, "no current client after a refused put")),
        }
    }
}
