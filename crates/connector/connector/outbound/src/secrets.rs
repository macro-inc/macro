//! Provider and service secrets: [`AwsSecrets`] on AWS Secrets Manager in
//! production, [`LocalSecrets`] from a file for local development only.
//!
//! # The secret's JSON
//!
//! Each secret is one JSON document; the binary reads one or a few (a
//! Secrets Manager secret holds at most 64 KiB) and they are merged. A
//! provider appears in exactly one of them, and `service` in at most one.
//!
//! ```json
//! {
//!   "service": {
//!     "sealer": { "current": 1, "keys": { "1": "<base64 of 32 bytes>" } }
//!   },
//!   "providers": {
//!     "notion": {
//!       "clients": {
//!         "current": { "id": "client-2", "secret": "<secret>", "auth": "basic" },
//!         "retired": [{ "id": "client-1", "secret": "<secret>", "auth": "post" }]
//!       }
//!     },
//!     "github-app": {
//!       "clients": { "current": { "id": "Iv1.abc", "secret": "<secret>", "auth": "post" } },
//!       "keys": { "app_id": "12345", "private_key": "<PEM>" }
//!     },
//!     "acme-public": {
//!       "clients": { "current": { "id": "public-client", "auth": "none" } }
//!     }
//!   }
//! }
//! ```
//!
//! - `service.sealer`: [`crate::seal::SealerKeys`]. The key the webhooks
//!   Macro receives are signed with isn't here: it is the binary's
//!   `CONNECTOR_EVENTS_SIGNING_SECRET`, one value the deploy writes for both
//!   sides. A `service.webhook_signing_key` written before is ignored.
//! - `providers.<provider ID>.clients`: the OAuth client new grants use
//!   (`current`) and the ones that still back live grants (`retired`). `auth`
//!   is `basic`, `post` (both need a `secret`) or `none` (a public client, no
//!   `secret`). Client IDs are unique within a provider.
//! - `providers.<provider ID>.keys`: other provider secrets by name (`app_id`,
//!   `private_key`).
//!
//! Unknown fields are refused, so a typo fails loudly. A document that doesn't
//! parse or validate is refused whole; errors name providers, client IDs and
//! JSON positions, never a secret value.

#[cfg(test)]
mod test;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use aws_sdk_secretsmanager::error::{ProvideErrorMetadata, SdkError};
use connector_core::model::{
    ClientAuth, ClientId, ClientSet, Error, OAuthClient, ProviderId, ProviderSecrets, Result,
    Secret,
};
use connector_core::ports::outbound::Secrets;
use serde::Deserialize;

use crate::seal::{AesSealer, SealerKeyError, SealerKeys};

/// How long [`AwsSecrets`] serves a fetched document before fetching again.
pub const DEFAULT_TTL: Duration = Duration::from_secs(300);

/// Secrets that belong to the service itself: the `service` section.
#[derive(Clone, Debug)]
pub struct ServiceSecrets {
    /// Keys for [`crate::seal::AesSealer`].
    pub sealer: SealerKeys,
}

/// A document that can't be used. Never quotes a secret value.
#[derive(Debug, thiserror::Error)]
pub enum DocumentError {
    /// The file couldn't be read.
    #[error("couldn't read the secrets file {0}")]
    Read(PathBuf),
    /// Secrets Manager didn't return the secret.
    #[error("couldn't fetch secret {secret_id} ({reason})")]
    Fetch {
        /// The secret asked for.
        secret_id: String,
        /// The SDK's error kind and AWS error code, nothing more.
        reason: String,
    },
    /// The secret holds binary data, not a JSON string.
    #[error("secret {0} has no string value")]
    NotAString(String),
    /// Not the documented JSON (the position only: serde's message can quote values).
    #[error("{source_name} is not the documented JSON (line {line}, column {column})")]
    Json {
        /// The secret ID or file path.
        source_name: String,
        /// Where parsing stopped.
        line: usize,
        /// Where parsing stopped.
        column: usize,
    },
    /// Two clients of one provider share an ID.
    #[error("provider {provider} lists client {client} twice")]
    DuplicateClient {
        /// The provider.
        provider: String,
        /// The repeated client ID.
        client: String,
    },
    /// A `basic` or `post` client without a secret, or a `none` client with one.
    #[error(
        "client {client} of provider {provider} must have a secret exactly when its auth isn't none"
    )]
    ClientSecret {
        /// The provider.
        provider: String,
        /// The client ID.
        client: String,
    },
    /// A provider appears in two documents.
    #[error("provider {0} appears in two secrets")]
    DuplicateProvider(String),
    /// Two documents have a `service` section.
    #[error("two secrets have a service section")]
    DuplicateService,
    /// The `service` section's sealer keys are unusable.
    #[error(transparent)]
    SealerKeys(#[from] SealerKeyError),
}

/// A parsed, validated set of documents.
#[derive(Clone, Debug, Default)]
pub struct SecretsDocument {
    providers: BTreeMap<ProviderId, ProviderSecrets>,
    service: Option<ServiceSecrets>,
}

impl SecretsDocument {
    /// Parses and validates one document; `source_name` (a secret ID or path)
    /// only labels errors.
    pub fn parse(source_name: &str, json: &str) -> std::result::Result<Self, DocumentError> {
        let parsed: DocumentJson = serde_json::from_str(json).map_err(|e| DocumentError::Json {
            source_name: source_name.to_owned(),
            line: e.line(),
            column: e.column(),
        })?;

        if let Some(service) = &parsed.service {
            AesSealer::new(&service.sealer)?;
        }

        let mut providers = BTreeMap::new();
        for (id, provider) in parsed.providers {
            let secrets = provider_secrets(&id, provider)?;
            providers.insert(ProviderId(id), secrets);
        }

        Ok(SecretsDocument {
            providers,
            service: parsed.service.map(|s| ServiceSecrets { sealer: s.sealer }),
        })
    }

    /// One document from several; a provider or the `service` section may
    /// appear in only one of them.
    pub fn merge(
        documents: impl IntoIterator<Item = SecretsDocument>,
    ) -> std::result::Result<Self, DocumentError> {
        let mut merged = SecretsDocument::default();
        for document in documents {
            for (id, secrets) in document.providers {
                if merged.providers.contains_key(&id) {
                    return Err(DocumentError::DuplicateProvider(id.0));
                }
                merged.providers.insert(id, secrets);
            }
            if let Some(service) = document.service {
                if merged.service.is_some() {
                    return Err(DocumentError::DuplicateService);
                }
                merged.service = Some(service);
            }
        }
        Ok(merged)
    }

    /// `NotFound` for a provider no document lists.
    pub fn provider(&self, id: &ProviderId) -> Result<ProviderSecrets> {
        self.providers.get(id).cloned().ok_or(Error::NotFound)
    }

    /// `NotFound` when no document has a `service` section.
    pub fn service(&self) -> Result<ServiceSecrets> {
        self.service.clone().ok_or(Error::NotFound)
    }
}

fn provider_secrets(
    provider: &str,
    json: ProviderJson,
) -> std::result::Result<ProviderSecrets, DocumentError> {
    let clients = match json.clients {
        None => None,
        Some(set) => {
            let current = client(provider, set.current)?;
            let mut retired = Vec::with_capacity(set.retired.len());
            for json in set.retired {
                let client = client(provider, json)?;
                let repeated = client.id == current.id
                    || retired.iter().any(|r: &OAuthClient| r.id == client.id);
                if repeated {
                    return Err(DocumentError::DuplicateClient {
                        provider: provider.to_owned(),
                        client: client.id.0,
                    });
                }
                retired.push(client);
            }
            Some(ClientSet { current, retired })
        }
    };

    Ok(ProviderSecrets {
        clients,
        keys: json
            .keys
            .into_iter()
            .map(|(name, value)| (name, value.into()))
            .collect(),
    })
}

fn client(provider: &str, json: ClientJson) -> std::result::Result<OAuthClient, DocumentError> {
    let valid = match (json.auth, &json.secret) {
        (ClientAuth::None, secret) => secret.is_none(),
        (ClientAuth::Basic | ClientAuth::Post, secret) => {
            secret.as_ref().is_some_and(|s| !s.0.is_empty())
        }
    };
    if !valid {
        return Err(DocumentError::ClientSecret {
            provider: provider.to_owned(),
            client: json.id,
        });
    }
    Ok(OAuthClient {
        id: ClientId(json.id),
        secret: json.secret.map(Secret::from),
        auth: json.auth,
    })
}

// ---------- The JSON ----------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DocumentJson {
    #[serde(default)]
    service: Option<ServiceJson>,
    #[serde(default)]
    providers: BTreeMap<String, ProviderJson>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ServiceJson {
    sealer: SealerKeys,
    /// The old home of the webhook signing key, now
    /// `CONNECTOR_EVENTS_SIGNING_SECRET`: accepted and ignored, so a
    /// document written before still parses.
    #[serde(default, rename = "webhook_signing_key")]
    _webhook_signing_key: Option<serde::de::IgnoredAny>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ProviderJson {
    #[serde(default)]
    clients: Option<ClientSetJson>,
    #[serde(default)]
    keys: BTreeMap<String, SecretJson>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClientSetJson {
    current: ClientJson,
    #[serde(default)]
    retired: Vec<ClientJson>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClientJson {
    id: String,
    #[serde(default)]
    secret: Option<SecretJson>,
    auth: ClientAuth,
}

/// A secret value in the JSON. No `Debug`, so it can't reach a log.
#[derive(Deserialize)]
#[serde(transparent)]
struct SecretJson(String);

impl From<SecretJson> for Secret {
    fn from(json: SecretJson) -> Self {
        Secret(json.0)
    }
}

// ---------- Secrets Manager ----------

/// [`Secrets`] on AWS Secrets Manager: the documented JSON in one or a few
/// secrets, fetched together and cached for a TTL.
///
/// One fetch at a time. While a refetch is in flight, every other caller is
/// served the cached copy at once; only with no document yet do callers wait
/// for the fetch. When a refetch fails, the last good document keeps being
/// served (and the failure logged) until the next TTL; with no good document
/// yet, calls are `Unavailable`.
pub struct AwsSecrets {
    client: aws_sdk_secretsmanager::Client,
    secret_ids: Vec<String>,
    ttl: Duration,
    /// Never held across an `await`.
    cache: std::sync::RwLock<Option<Cached>>,
    /// Held by the one caller fetching.
    fetching: tokio::sync::Mutex<()>,
}

#[derive(Clone)]
struct Cached {
    document: Arc<SecretsDocument>,
    fetched_at: Instant,
}

impl AwsSecrets {
    /// Reads `secret_ids` (names or ARNs) with `config` (the
    /// `macro_aws_config` one), caching for `ttl` ([`DEFAULT_TTL`] in
    /// production).
    pub fn new(config: &aws_types::SdkConfig, secret_ids: Vec<String>, ttl: Duration) -> Self {
        AwsSecrets {
            client: aws_sdk_secretsmanager::Client::new(config),
            secret_ids,
            ttl,
            cache: std::sync::RwLock::new(None),
            fetching: tokio::sync::Mutex::new(()),
        }
    }

    /// Fetches now and caches the result: call at startup so a missing or
    /// malformed secret fails the boot with a clear error.
    pub async fn load(&self) -> std::result::Result<Arc<SecretsDocument>, DocumentError> {
        let _fetching = self.fetching.lock().await;
        let document = Arc::new(self.fetch().await?);
        self.store(document.clone());
        Ok(document)
    }

    /// The `service` section. `NotFound` when no secret has one.
    pub async fn service(&self) -> Result<ServiceSecrets> {
        self.document().await?.service()
    }

    fn cached(&self) -> Option<Cached> {
        self.cache
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    fn store(&self, document: Arc<SecretsDocument>) {
        *self
            .cache
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(Cached {
            document,
            fetched_at: Instant::now(),
        });
    }

    async fn document(&self) -> Result<Arc<SecretsDocument>> {
        let cached = self.cached();
        if let Some(cached) = &cached
            && cached.fetched_at.elapsed() < self.ttl
        {
            return Ok(cached.document.clone());
        }

        let _fetching = match (&cached, self.fetching.try_lock()) {
            (_, Ok(fetching)) => fetching,
            // Someone is refetching: serve the stale copy meanwhile.
            (Some(stale), Err(_)) => return Ok(stale.document.clone()),
            // Nothing to serve yet: wait for that fetch, then use its result.
            (None, Err(_)) => {
                let fetching = self.fetching.lock().await;
                if let Some(cached) = self.cached() {
                    return Ok(cached.document);
                }
                fetching
            }
        };
        // Another caller may have refreshed between the read and the lock.
        if let Some(cached) = self.cached()
            && cached.fetched_at.elapsed() < self.ttl
        {
            return Ok(cached.document);
        }

        match self.fetch().await {
            Ok(document) => {
                let document = Arc::new(document);
                self.store(document.clone());
                Ok(document)
            }
            Err(error) => {
                tracing::error!(error = %error, "fetching the connector's secrets failed");
                let stale = self.cached().ok_or(Error::Unavailable)?;
                // Serve the last good document, and retry only after another
                // TTL rather than making every caller wait on a failing fetch.
                self.store(stale.document.clone());
                Ok(stale.document)
            }
        }
    }

    #[tracing::instrument(
        name = "connector.secrets.fetch",
        skip_all,
        fields(secrets.count = self.secret_ids.len()),
        err
    )]
    async fn fetch(&self) -> std::result::Result<SecretsDocument, DocumentError> {
        let mut documents = Vec::with_capacity(self.secret_ids.len());
        for secret_id in &self.secret_ids {
            let response = self
                .client
                .get_secret_value()
                .secret_id(secret_id)
                .send()
                .await
                .map_err(|e| DocumentError::Fetch {
                    secret_id: secret_id.clone(),
                    reason: sdk_reason(&e),
                })?;
            let json = response
                .secret_string()
                .ok_or_else(|| DocumentError::NotAString(secret_id.clone()))?;
            documents.push(SecretsDocument::parse(secret_id, json)?);
        }
        SecretsDocument::merge(documents)
    }
}

/// The SDK error's kind and AWS code: never its message or raw response.
fn sdk_reason<E: ProvideErrorMetadata, R>(error: &SdkError<E, R>) -> String {
    match error {
        SdkError::ServiceError(service) => {
            format!(
                "service error {}",
                service.err().code().unwrap_or("without a code")
            )
        }
        SdkError::TimeoutError(_) => "timeout".to_owned(),
        SdkError::DispatchFailure(_) => "dispatch failure".to_owned(),
        SdkError::ResponseError(_) => "unreadable response".to_owned(),
        SdkError::ConstructionFailure(_) => "request construction failed".to_owned(),
        _ => "unknown SDK error".to_owned(),
    }
}

#[async_trait]
impl Secrets for AwsSecrets {
    async fn provider(&self, id: &ProviderId) -> Result<ProviderSecrets> {
        self.document().await?.provider(id)
    }
}

// ---------- Local file ----------

/// [`Secrets`] from a file in the documented JSON, read once. For local
/// development only: the binary uses it only behind an explicit flag, never
/// as a fallback for Secrets Manager.
#[derive(Debug)]
pub struct LocalSecrets {
    document: SecretsDocument,
}

impl LocalSecrets {
    /// Reads and validates `path`.
    pub fn from_file(path: &Path) -> std::result::Result<Self, DocumentError> {
        let json =
            std::fs::read_to_string(path).map_err(|_| DocumentError::Read(path.to_owned()))?;
        Ok(LocalSecrets {
            document: SecretsDocument::parse(&path.display().to_string(), &json)?,
        })
    }

    /// The `service` section. `NotFound` when the file has none.
    pub fn service(&self) -> Result<ServiceSecrets> {
        self.document.service()
    }
}

#[async_trait]
impl Secrets for LocalSecrets {
    async fn provider(&self, id: &ProviderId) -> Result<ProviderSecrets> {
        self.document.provider(id)
    }
}
