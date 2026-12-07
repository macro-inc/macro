//! The migration: every Macro Connect connection of one customer, opened with
//! Connect's seal, mapped to a provider, credential and issuing client, and
//! (with `apply`) sealed with the new `Vault` and stored through
//! `ConnectionRepo`. A row whose client the new service can't name, whose app
//! or user is unknown, or whose envelope doesn't open is refused: reported,
//! never written. Nothing is revoked anywhere.
//!
//! Re-runs are idempotent: a row's new `ConnectionId` is derived from its old
//! ID, and a row already stored under it is left alone (the new service may
//! have refreshed it since; writing the old token back would undo that).

#[cfg(test)]
mod test;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use connector_core::model::{
    Account, AccountId, ClientAuth, ClientId, Connection, ConnectionConfig, ConnectionId,
    Credential, Error as PortError, MacroUserId, OAuthClient, ProviderId, Scope, Secret, Status,
    StoredConnection,
};
use connector_core::ports::outbound::{ClientRegistry, ConnectionRepo, Secrets, Vault};
use connector_defs::{ConnectApp, ConnectClient, Partition, connect_app};
use macro_kms::Kms;
use sha2::{Digest, Sha256};
use tracing::Instrument;
use url::Url;
use uuid::Uuid;

use crate::clients::ClientImport;
use crate::old::{OldConnection, OldDcrClient, OldStore, SourceError};
use crate::old_seal::{GrantData, OldSeal, OpenError};

/// Namespace of the derived connection IDs (UUIDv5 of the old connection ID).
/// Never change it: re-runs would stop recognizing what they stored.
pub const CONNECTION_ID_NAMESPACE: Uuid =
    Uuid::from_u128(0x5c0c_0e7e_6d1a_4c55_9a3f_c0aa_ec70_0001);

/// Account ID prefix for a row without `vendor_account`.
const NO_VENDOR_ACCOUNT_PREFIX: &str = "connect:";
/// Connect's token type for a pasted API key.
const API_KEY_TOKEN_TYPE: &str = "api_key";
/// The suffix of Connect's hidden REST-flow rows.
const API_ROW_SUFFIX: &str = ":api";
/// Connect's CIMD document and per-customer document paths.
const CIMD_PATH: &str = "/v1/oauth/client-metadata.json";
const PARTITION_SALT: &str = "connect-oauth-client:";
const STATUS_ACTIVE: &str = "active";
const STATUS_NEEDS_REAUTH: &str = "needs_reauth";
/// Config keys the core's MCP parts read (`connector_core::mcp`).
const SERVER_URL_KEY: &str = "server_url";
const RESOURCE_KEY: &str = "resource";
const ISSUER_KEY: &str = "issuer";
const TENANT_PLACEHOLDER: &str = "{tenant}";

/// The new store's ports. The binary wires the production adapters; tests
/// the testkit's.
#[derive(Clone)]
pub struct Ports {
    /// Seals each credential for (user, new connection ID).
    pub vault: Arc<dyn Vault>,
    /// Where connections go.
    pub connections: Arc<dyn ConnectionRepo>,
    /// Provider secrets: own clients, current and retired.
    pub secrets: Arc<dyn Secrets>,
    /// DCR registrations, read to skip the ones already carried.
    pub clients: Arc<dyn ClientRegistry>,
    /// DCR registrations, written (the port can't add a replaced client).
    pub client_import: Arc<dyn ClientImport>,
}

/// What to migrate and how.
#[derive(Clone, Debug)]
pub struct Options {
    /// The Connect customer whose grants move (Macro's). Other customers'
    /// rows aren't read.
    pub customer: Uuid,
    /// Connect's apps and their providers (`connector_defs::connect_apps`).
    pub apps: Vec<ConnectApp>,
    /// The label a migrated connection shows until an identify replaces it,
    /// by provider (the definitions' names); the provider ID when missing.
    pub labels: BTreeMap<ProviderId, String>,
    /// Origins the new service serves Connect's Client ID Metadata Documents
    /// on; a CIMD grant whose client ID is on another origin is refused.
    pub cimd_origins: Vec<Url>,
    /// Issuers whose DCR clients authenticate with `client_secret_post`
    /// (every other confidential DCR client is Basic, Connect's default).
    pub client_secret_post_issuers: BTreeSet<String>,
    /// Write; without it nothing is sealed or stored.
    pub apply: bool,
}

/// What happened to one row.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, strum::IntoStaticStr, strum::Display,
)]
#[strum(serialize_all = "snake_case")]
pub enum Outcome {
    /// Sealed and stored.
    Migrated,
    /// Would be stored (dry run).
    WouldMigrate,
    /// Already stored under its derived ID; left alone.
    AlreadyMigrated,
    /// Refused: no app entry for the row's `app_id` (and tenant).
    UnknownApp,
    /// Refused: `external_user_id` isn't a Macro user ID.
    BadUser,
    /// Refused: a status other than `active` or `needs_reauth`.
    BadStatus,
    /// Refused: the connection has no `grants` row.
    NoGrant,
    /// Refused: the envelope isn't Connect's layout.
    MalformedEnvelope,
    /// Refused: the envelope doesn't open (tampered, or bound elsewhere).
    Undecryptable,
    /// Refused: it opened, but isn't `GrantData`.
    BadPlaintext,
    /// Refused: an API key where a token belongs, or the reverse.
    UnexpectedTokenType,
    /// Refused: the row's registration kind isn't the app's.
    ClientKindMismatch,
    /// Refused: a customer's own client, which the new service doesn't hold.
    CustomerAppClient,
    /// Refused: no `oauth_client_id`.
    NoClientId,
    /// Refused: the new service can't name the client (not in the
    /// provider's secrets, no DCR registration, a CIMD document on an origin
    /// it doesn't serve or for another customer's partition).
    UnknownClient,
    /// Refused: the DCR client's secret doesn't open.
    ClientSecretUndecryptable,
    /// Refused: `oauth_issuer` isn't an https URL.
    BadIssuer,
    /// Refused: no usable MCP server URL (a template without its tenant).
    BadServerUrl,
    /// Refused: the app keeps its tenant in config, and the row has none.
    MissingTenant,
    /// Refused: the user already has a connection to that provider and
    /// account in the new store (connected there since); it wins.
    AccountTaken,
}

impl Outcome {
    /// Whether the row was refused.
    pub fn is_refusal(self) -> bool {
        !matches!(
            self,
            Outcome::Migrated | Outcome::WouldMigrate | Outcome::AlreadyMigrated
        )
    }
}

/// One row's result. Holds no user ID and no secret.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowReport {
    /// Connect's connection ID.
    pub old_connection: Uuid,
    /// Connect's `app_id`.
    pub app_id: String,
    /// The provider it maps to, once known.
    pub provider: Option<ProviderId>,
    /// The new connection ID, once known.
    pub connection: Option<ConnectionId>,
    /// What happened.
    pub outcome: Outcome,
}

/// The run's result.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// Every row read, in order.
    pub rows: Vec<RowReport>,
    /// DCR registrations added to the registry (or, dry, that would be).
    pub clients_carried: usize,
    /// DCR registrations the migrated rows need that were already there.
    pub clients_present: usize,
    /// The customer's CIMD partition, when a migrated grant's client is its
    /// per-customer document: the service must serve it
    /// (`CONNECTOR_CIMD_PARTITIONS`).
    pub cimd_partition: Option<String>,
}

impl Report {
    /// Rows by (app ID, outcome).
    pub fn counts(&self) -> BTreeMap<(String, Outcome), usize> {
        let mut counts = BTreeMap::new();
        for row in &self.rows {
            *counts.entry((row.app_id.clone(), row.outcome)).or_insert(0) += 1;
        }
        counts
    }

    /// Rows by outcome.
    pub fn totals(&self) -> BTreeMap<Outcome, usize> {
        let mut totals = BTreeMap::new();
        for row in &self.rows {
            *totals.entry(row.outcome).or_insert(0) += 1;
        }
        totals
    }

    /// How many rows were refused.
    pub fn refused(&self) -> usize {
        self.rows.iter().filter(|r| r.outcome.is_refusal()).count()
    }
}

/// The run stopped; what was stored before stays, and a re-run continues.
#[derive(Debug, thiserror::Error)]
pub enum MigrateError {
    /// Reading the old database failed.
    #[error(transparent)]
    Source(#[from] SourceError),
    /// KMS was unavailable while opening a row (nothing was decided about it).
    #[error("KMS was unavailable opening Connect row {0}; rerun")]
    KmsUnavailable(Uuid),
    /// A port of the new store failed.
    #[error("the connector store failed ({op}): {error}")]
    Store {
        /// What the job was doing.
        op: &'static str,
        /// The port's error.
        error: PortError,
    },
    /// The store kept another ID for a row it just accepted.
    #[error("connection {wanted} was stored as {kept}")]
    IdMismatch {
        /// The derived ID.
        wanted: String,
        /// The ID the store returned.
        kept: String,
    },
}

fn store(op: &'static str) -> impl FnOnce(PortError) -> MigrateError {
    move |error| MigrateError::Store { op, error }
}

/// The derived ID of Connect connection `old`: UUIDv5, the same on every run.
pub fn connection_id(old: Uuid) -> ConnectionId {
    ConnectionId(Uuid::new_v5(&CONNECTION_ID_NAMESPACE, old.as_bytes()).to_string())
}

/// Connect's per-customer client partition (`client_partition`): the first
/// 16 bytes of SHA-256(`connect-oauth-client:<customer>`), lowercase hex.
pub fn client_partition(customer: Uuid) -> String {
    Sha256::digest(format!("{PARTITION_SALT}{customer}").as_bytes())
        .iter()
        .take(16)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A DCR registration a migrated row needs.
struct DcrNeed {
    issuer: Url,
    client: OAuthClient,
    /// Connect's current client, registered with the shared callback: new
    /// consents can use it.
    may_be_current: bool,
}

/// A row ready to store.
struct Planned {
    report: usize,
    row: StoredConnection,
    credential: Credential,
    dcr: Option<DcrNeed>,
}

/// Runs the migration over `source` (opened with `seal`) into `ports`.
pub async fn migrate<K: Kms>(
    source: &dyn OldStore,
    seal: &OldSeal<K>,
    ports: &Ports,
    opts: &Options,
) -> Result<Report, MigrateError> {
    let span = tracing::info_span!(
        "connector.migrate",
        apply = opts.apply,
        rows = tracing::field::Empty,
        refused = tracing::field::Empty,
    );
    let res = run(source, seal, ports, opts)
        .instrument(span.clone())
        .await;
    if let Ok(report) = &res {
        span.record("rows", report.rows.len());
        span.record("refused", report.refused());
    }
    res
}

async fn run<K: Kms>(
    source: &dyn OldStore,
    seal: &OldSeal<K>,
    ports: &Ports,
    opts: &Options,
) -> Result<Report, MigrateError> {
    let rows = source.connections(opts.customer).await?;
    let dcr_rows = source.dcr_clients().await?;
    let mut planner = Planner {
        seal,
        ports,
        opts,
        dcr_rows: &dcr_rows,
        dcr_secrets: BTreeMap::new(),
    };

    let mut report = Report::default();
    let mut planned = Vec::new();
    for row in &rows {
        let index = report.rows.len();
        let mut entry = RowReport {
            old_connection: row.id,
            app_id: row.app_id.clone(),
            provider: None,
            connection: None,
            outcome: Outcome::WouldMigrate,
        };
        match planner.plan(row, &mut entry).await? {
            Ok((stored, credential, dcr)) => {
                let outcome = existing(ports, &stored).await?;
                match outcome {
                    Some(outcome) => entry.outcome = outcome,
                    None => planned.push(Planned {
                        report: index,
                        row: stored,
                        credential,
                        dcr,
                    }),
                }
            }
            Err(outcome) => entry.outcome = outcome,
        }
        if entry.outcome.is_refusal() {
            tracing::warn!(
                old_connection = %row.id,
                app_id = %row.app_id,
                outcome = %entry.outcome,
                "connector.migrate.refused"
            );
        }
        report.rows.push(entry);
    }

    let partitioned = report.rows.iter().any(|r| {
        !r.outcome.is_refusal()
            && opts
                .apps
                .iter()
                .any(|a| a.app_id == r.app_id && a.partition == Some(Partition::CimdDocument))
    });
    report.cimd_partition = partitioned.then(|| client_partition(opts.customer));

    let (carried, present) = carry_clients(ports, &planned, opts.apply).await?;
    report.clients_carried = carried;
    report.clients_present = present;

    for p in planned {
        if opts.apply {
            store_row(ports, p.row, &p.credential).await?;
        }
        if let Some(entry) = report.rows.get_mut(p.report) {
            entry.outcome = if opts.apply {
                Outcome::Migrated
            } else {
                Outcome::WouldMigrate
            };
        }
    }
    Ok(report)
}

/// `AlreadyMigrated` when the derived ID is stored, `AccountTaken` when the
/// user has the same (provider, account) under another ID, else `None`.
async fn existing(ports: &Ports, row: &StoredConnection) -> Result<Option<Outcome>, MigrateError> {
    let c = &row.connection;
    match ports.connections.get(&c.user, &c.id).await {
        Ok(_) => return Ok(Some(Outcome::AlreadyMigrated)),
        Err(PortError::NotFound) => {}
        Err(e) => return Err(store("connections.get")(e)),
    }
    let taken = ports
        .connections
        .list(&c.user)
        .await
        .map_err(store("connections.list"))?
        .iter()
        .any(|other| other.provider == c.provider && other.account.id == c.account.id);
    Ok(taken.then_some(Outcome::AccountTaken))
}

/// Adds the DCR registrations the planned rows need and the registry lacks.
/// Connect's current client becomes current only at an issuer with none and
/// only if new consents can use it (not a per-customer callback client);
/// every other one is stored behind the current one. Returns (added, present).
async fn carry_clients(
    ports: &Ports,
    planned: &[Planned],
    apply: bool,
) -> Result<(usize, usize), MigrateError> {
    let mut by_issuer: BTreeMap<Url, BTreeMap<ClientId, (OAuthClient, bool)>> = BTreeMap::new();
    for need in planned.iter().filter_map(|p| p.dcr.as_ref()) {
        by_issuer.entry(need.issuer.clone()).or_default().insert(
            need.client.id.clone(),
            (need.client.clone(), need.may_be_current),
        );
    }
    let (mut carried, mut present) = (0, 0);
    for (issuer, clients) in by_issuer {
        let mut missing = Vec::new();
        for (id, client) in clients {
            let found = ports
                .clients
                .get(&issuer, &id)
                .await
                .map_err(store("clients.get"))?;
            if found.is_some() {
                present += 1;
            } else {
                missing.push(client);
            }
        }
        if missing.is_empty() {
            continue;
        }
        carried += missing.len();
        if !apply {
            continue;
        }
        let has_current = ports
            .clients
            .current(&issuer)
            .await
            .map_err(store("clients.current"))?
            .is_some();
        let make_current = if has_current {
            None
        } else {
            missing
                .iter()
                .find(|(_, may)| *may)
                .map(|(c, _)| c.id.clone())
        };
        // The one becoming current goes last.
        missing.sort_by_key(|(c, _)| Some(&c.id) == make_current.as_ref());
        for (client, _) in missing {
            let current = Some(&client.id) == make_current.as_ref();
            ports
                .client_import
                .add(&issuer, client, current)
                .await
                .map_err(store("clients.add"))?;
        }
    }
    Ok((carried, present))
}

#[tracing::instrument(
    name = "connector.migrate.store",
    skip_all,
    fields(connection_id = %row.connection.id.0, provider = %row.connection.provider.0)
)]
async fn store_row(
    ports: &Ports,
    mut row: StoredConnection,
    credential: &Credential,
) -> Result<(), MigrateError> {
    let wanted = row.connection.id.clone();
    row.sealed = ports
        .vault
        .seal(&row.connection.user, &wanted, credential)
        .await
        .map_err(store("vault.seal"))?;
    let stored = ports
        .connections
        .upsert(row)
        .await
        .map_err(store("connections.upsert"))?;
    if stored.connection.id != wanted {
        return Err(MigrateError::IdMismatch {
            wanted: wanted.0,
            kept: stored.connection.id.0,
        });
    }
    Ok(())
}

/// How a row maps: the app's own grant, or the API key stored beside it.
enum Mapping<'a> {
    Grant(&'a ConnectApp),
    ApiKey(ProviderId),
}

/// Connect's `oauth_registration_kind`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, strum::EnumString)]
#[strum(serialize_all = "snake_case")]
enum Registration {
    OwnApp,
    Cimd,
    Dcr,
    CustomerApp,
}

type Plan = (StoredConnection, Credential, Option<DcrNeed>);

struct Planner<'a, K> {
    seal: &'a OldSeal<K>,
    ports: &'a Ports,
    opts: &'a Options,
    dcr_rows: &'a [OldDcrClient],
    /// Opened DCR client secrets by (issuer, client ID), so each opens once.
    dcr_secrets: BTreeMap<(String, String), Result<Option<Secret>, Outcome>>,
}

impl<K: Kms> Planner<'_, K> {
    /// The row to store, or the refusal. `Err` only for failures that stop
    /// the run.
    async fn plan(
        &mut self,
        row: &OldConnection,
        entry: &mut RowReport,
    ) -> Result<Result<Plan, Outcome>, MigrateError> {
        let Ok(user) = MacroUserId::try_from(row.external_user_id.clone()) else {
            return Ok(Err(Outcome::BadUser));
        };
        let status = match row.status.as_str() {
            STATUS_ACTIVE => Status::Active,
            STATUS_NEEDS_REAUTH => Status::NeedsReauth,
            _ => return Ok(Err(Outcome::BadStatus)),
        };
        let Some(mapping) = mapping(self.opts, row) else {
            return Ok(Err(Outcome::UnknownApp));
        };
        let provider = match &mapping {
            Mapping::Grant(app) => app.provider.clone(),
            Mapping::ApiKey(provider) => provider.clone(),
        };
        entry.provider = Some(provider.clone());
        let id = connection_id(row.id);
        entry.connection = Some(id.clone());

        let Some(grant) = &row.grant else {
            return Ok(Err(Outcome::NoGrant));
        };
        let data = match self
            .seal
            .open_grant(row.customer_id, row.id, &grant.envelope)
            .await
        {
            Ok(data) => data,
            Err(OpenError::Unavailable) => return Err(MigrateError::KmsUnavailable(row.id)),
            Err(OpenError::Malformed) => return Ok(Err(Outcome::MalformedEnvelope)),
            Err(OpenError::Refused) => return Ok(Err(Outcome::Undecryptable)),
            Err(OpenError::BadPlaintext) => return Ok(Err(Outcome::BadPlaintext)),
        };
        let is_key = data.token_type == API_KEY_TOKEN_TYPE;

        let (credential, client, config, dcr) = match mapping {
            Mapping::ApiKey(_) => {
                if !is_key {
                    return Ok(Err(Outcome::UnexpectedTokenType));
                }
                let credential = Credential::Key(data.access_token);
                (credential, None, ConnectionConfig::default(), None)
            }
            Mapping::Grant(app) => {
                if is_key {
                    return Ok(Err(Outcome::UnexpectedTokenType));
                }
                let (client, config, dcr) = match self.client(row, app).await? {
                    Ok(found) => found,
                    Err(outcome) => return Ok(Err(outcome)),
                };
                (token(&data, grant), Some(client), config, dcr)
            }
        };

        let stored_expiry = stored_expiry(&credential, grant);
        let account_id = row
            .vendor_account
            .clone()
            .unwrap_or_else(|| format!("{NO_VENDOR_ACCOUNT_PREFIX}{}", row.id));
        let label = self
            .opts
            .labels
            .get(&provider)
            .cloned()
            .unwrap_or_else(|| provider.0.clone());
        let stored = StoredConnection {
            connection: Connection {
                id,
                user,
                provider,
                account: Account {
                    id: AccountId(account_id),
                    label,
                },
                scopes: row.scopes.iter().cloned().map(Scope).collect(),
                status,
            },
            config,
            sealed: connector_core::model::Sealed(Vec::new()),
            client,
            expires_at: stored_expiry,
            issued_at: None,
            version: 1,
        };
        Ok(Ok((stored, credential, dcr)))
    }

    /// The issuing client and the config its refreshes need.
    async fn client(
        &mut self,
        row: &OldConnection,
        app: &ConnectApp,
    ) -> Result<Result<(ClientId, ConnectionConfig, Option<DcrNeed>), Outcome>, MigrateError> {
        let kind = row
            .oauth_registration_kind
            .as_deref()
            .and_then(|k| k.parse::<Registration>().ok());
        let expected = match app.client {
            ConnectClient::Own => Registration::OwnApp,
            ConnectClient::Cimd => Registration::Cimd,
            ConnectClient::Dcr => Registration::Dcr,
        };
        match kind {
            Some(Registration::CustomerApp) => return Ok(Err(Outcome::CustomerAppClient)),
            Some(k) if k == expected => {}
            _ => return Ok(Err(Outcome::ClientKindMismatch)),
        }
        let Some(client_id) = row.oauth_client_id.clone().map(ClientId) else {
            return Ok(Err(Outcome::NoClientId));
        };
        let mut config = ConnectionConfig::default();
        if let Some(key) = &app.tenant_config {
            let Some(tenant) = &row.tenant else {
                return Ok(Err(Outcome::MissingTenant));
            };
            config.0.insert(key.clone(), tenant.clone());
        }

        match app.client {
            ConnectClient::Own => {
                let secrets = match self.ports.secrets.provider(&app.provider).await {
                    Ok(s) => s,
                    Err(PortError::NotFound) => return Ok(Err(Outcome::UnknownClient)),
                    Err(e) => return Err(store("secrets.provider")(e)),
                };
                let known = secrets
                    .clients
                    .as_ref()
                    .is_some_and(|set| set.by_id(&client_id).is_some());
                if !known {
                    return Ok(Err(Outcome::UnknownClient));
                }
                Ok(Ok((client_id, config, None)))
            }
            ConnectClient::Cimd => {
                let (issuer, server) = match mcp_config(row, app) {
                    Ok(found) => found,
                    Err(outcome) => return Ok(Err(outcome)),
                };
                if !self.names_cimd(row, app, &client_id) {
                    return Ok(Err(Outcome::UnknownClient));
                }
                insert_mcp(&mut config, &issuer, &server);
                Ok(Ok((client_id, config, None)))
            }
            ConnectClient::Dcr => {
                let (issuer, server) = match mcp_config(row, app) {
                    Ok(found) => found,
                    Err(outcome) => return Ok(Err(outcome)),
                };
                let Some(old) = self
                    .dcr_rows
                    .iter()
                    .find(|c| c.issuer == issuer.0 && c.client_id == client_id.0)
                else {
                    return Ok(Err(Outcome::UnknownClient));
                };
                let secret = match self.dcr_secret(row.id, old).await? {
                    Ok(secret) => secret,
                    Err(outcome) => return Ok(Err(outcome)),
                };
                let auth = match (
                    &secret,
                    self.opts.client_secret_post_issuers.contains(&issuer.0),
                ) {
                    (None, _) => ClientAuth::None,
                    (Some(_), true) => ClientAuth::Post,
                    (Some(_), false) => ClientAuth::Basic,
                };
                let need = DcrNeed {
                    issuer: issuer.1.clone(),
                    client: OAuthClient {
                        id: client_id.clone(),
                        secret,
                        auth,
                    },
                    may_be_current: !old.replaced && app.partition != Some(Partition::DcrCallback),
                };
                insert_mcp(&mut config, &issuer, &server);
                Ok(Ok((client_id, config, Some(need))))
            }
        }
    }

    /// Whether `id` is a metadata document the new service serves: on one of
    /// its origins, at the shared path, or at this customer's partition for
    /// an app with per-customer documents.
    fn names_cimd(&self, row: &OldConnection, app: &ConnectApp, id: &ClientId) -> bool {
        let Ok(url) = Url::parse(&id.0) else {
            return false;
        };
        let origin_known = self
            .opts
            .cimd_origins
            .iter()
            .any(|o| o.origin() == url.origin());
        let path = match app.partition {
            Some(Partition::CimdDocument) => format!(
                "/v1/oauth/clients/{}/client-metadata.json",
                client_partition(row.customer_id)
            ),
            _ => CIMD_PATH.to_owned(),
        };
        origin_known
            && url.scheme() == "https"
            && url.path() == path
            && url.query().is_none()
            && url.fragment().is_none()
            // The ID is recorded verbatim, so it must be what Url writes.
            && url.as_str() == id.0
    }

    async fn dcr_secret(
        &mut self,
        row: Uuid,
        old: &OldDcrClient,
    ) -> Result<Result<Option<Secret>, Outcome>, MigrateError> {
        let key = (old.issuer.clone(), old.client_id.clone());
        if let Some(found) = self.dcr_secrets.get(&key) {
            return Ok(found.clone());
        }
        let found = match &old.secret {
            None => Ok(None),
            Some(envelope) => match self
                .seal
                .open_client_secret(&old.issuer, &old.redirect_uri, envelope)
                .await
            {
                Ok(secret) => Ok(Some(secret)),
                Err(OpenError::Unavailable) => {
                    return Err(MigrateError::KmsUnavailable(row));
                }
                Err(_) => Err(Outcome::ClientSecretUndecryptable),
            },
        };
        self.dcr_secrets.insert(key, found.clone());
        Ok(found)
    }
}

/// The app entry a row maps to: its own (by app ID and tenant), else the
/// app whose API key it holds (`<app>:api` beside an app with
/// `api_key_provider`).
fn mapping<'o>(opts: &'o Options, row: &OldConnection) -> Option<Mapping<'o>> {
    if let Some(app) = connect_app(&opts.apps, &row.app_id, row.tenant.as_deref()) {
        return Some(Mapping::Grant(app));
    }
    opts.apps.iter().find_map(|app| {
        let provider = app.api_key_provider.as_ref()?;
        (format!("{}{API_ROW_SUFFIX}", app.app_id) == row.app_id)
            .then(|| Mapping::ApiKey(provider.clone()))
    })
}

/// (issuer as stored, issuer parsed) and the MCP server URL of a CIMD or DCR
/// row: `connection_tenants.mcp_url`, else the app's URL with the tenant.
fn mcp_config(row: &OldConnection, app: &ConnectApp) -> Result<((String, Url), Url), Outcome> {
    let issuer = row.oauth_issuer.clone().ok_or(Outcome::BadIssuer)?;
    let parsed = Url::parse(&issuer)
        .ok()
        .filter(|u| u.scheme() == "https")
        .ok_or(Outcome::BadIssuer)?;
    let server = match (&row.tenant_mcp_url, &app.mcp_url) {
        (Some(url), _) => url.clone(),
        (None, Some(template)) if template.contains(TENANT_PLACEHOLDER) => {
            let tenant = row.tenant.as_deref().ok_or(Outcome::BadServerUrl)?;
            template.replace(TENANT_PLACEHOLDER, tenant)
        }
        (None, Some(url)) => url.clone(),
        (None, None) => return Err(Outcome::BadServerUrl),
    };
    let server = Url::parse(&server)
        .ok()
        .filter(|u| u.scheme() == "https")
        .ok_or(Outcome::BadServerUrl)?;
    Ok(((issuer, parsed), server))
}

/// Connect sent `resource` = the server URL as `url::Url` writes it, so a
/// refresh sends the same.
fn insert_mcp(config: &mut ConnectionConfig, issuer: &(String, Url), server: &Url) {
    config
        .0
        .insert(SERVER_URL_KEY.to_owned(), server.as_str().to_owned());
    config
        .0
        .insert(RESOURCE_KEY.to_owned(), server.as_str().to_owned());
    config.0.insert(ISSUER_KEY.to_owned(), issuer.0.clone());
}

fn secs(at: chrono::DateTime<chrono::Utc>) -> Option<u64> {
    u64::try_from(at.timestamp()).ok()
}

fn token(data: &GrantData, grant: &crate::old::OldGrant) -> Credential {
    Credential::Token {
        access: data.access_token.clone(),
        refresh: data.refresh_token.clone(),
        expires_at: data
            .expires_at
            .or(grant.access_token_expires_at)
            .and_then(secs),
    }
}

/// The row's `expires_at`: the token's expiry, pulled forward to Connect's
/// keep-alive deadline (`refresh_by`) for a grant that can refresh, so the
/// new service's sweep refreshes it before an idle refresh token dies.
fn stored_expiry(credential: &Credential, grant: &crate::old::OldGrant) -> Option<u64> {
    let expires = credential.expires_at();
    let refreshable = matches!(
        credential,
        Credential::Token {
            refresh: Some(_),
            ..
        }
    );
    let keep_alive = grant.refresh_by.and_then(secs).filter(|_| refreshable);
    match (expires, keep_alive) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}
