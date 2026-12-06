//! The service's config, from its environment.

use connect_connections::domain::oauth::{Client, LegacyHost};
use connect_core::domain::{CustomerApiKey, models::validate_origin};
use connect_registry::{App, ClientRegistration, Status};
use macro_config::MacroConfigError;
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

/// Every key Connect reads, named exactly as infra writes them into
/// `APP_SECRETS_JSON` (the process environment when that is absent). No
/// `Debug`: it holds secrets. Values Connect checks itself stay text, so their
/// errors name only the key.
#[derive(macro_config::MacroConfig)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct ConnectEnv {
    /// First, so a missing one is reported first.
    pub connect_public_url: String,
    pub database_url: String,
    #[macro_config_default(8080)]
    pub port: u16,
    pub connect_vendor_mocks: Option<String>,
    pub connect_kms_key_id: Option<String>,
    pub connect_local_wrapping_key: Option<String>,
    pub connect_legacy_public_url: Option<String>,
    pub connect_legacy_callback_apps: Option<String>,
    pub connect_customers: Option<String>,
    pub connect_admin_email_from: Option<String>,
    pub connect_operator_key_hashes: Option<String>,
    pub connect_admin_totp_secret: Option<String>,
    pub connect_signup_daily_limit: Option<String>,
    pub connect_preview_apps: Option<String>,
    pub connect_whole_grants_shared_with: Option<String>,
    /// `{"<app id>": {"client_id": "…", "client_secret": "…"}}` for every
    /// live app that needs Connect's own OAuth app.
    pub connect_own_app_credentials: Option<String>,
}

/// A config error that names the offending key, never its value.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("missing required config value: {0}")]
    Missing(&'static str),
    #[error("invalid config value: {0}")]
    Invalid(&'static str),
    #[error(transparent)]
    Load(MacroConfigError),
}

impl From<MacroConfigError> for ConfigError {
    fn from(error: MacroConfigError) -> Self {
        match error {
            MacroConfigError::MissingRequiredValue(key) => Self::Missing(key),
            other => Self::Load(other),
        }
    }
}

/// One app's credentials in `CONNECT_OWN_APP_CREDENTIALS`. No `Debug`: it
/// holds a secret.
#[derive(Deserialize)]
struct OwnAppCredential {
    client_id: String,
    client_secret: String,
    /// The app's earlier clients, whose grants still refresh with them.
    #[serde(default)]
    retired: Vec<RetiredOwnAppCredential>,
}

/// One of an app's earlier clients in `CONNECT_OWN_APP_CREDENTIALS`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RetiredOwnAppCredential {
    client_id: String,
    client_secret: String,
}

/// The per-app `<APP>_CLIENT_ID`, `_CLIENT_SECRET` and `_RETIRED_CLIENTS`
/// keys each own-app app's credentials have in `CONNECT_OWN_APP_CREDENTIALS`,
/// so `load_own_apps` and `load_retired_own_apps` read both sources alike.
/// An app in this key never falls back to an old key: no `retired` list is
/// an empty one.
fn own_app_credential_keys(text: &str) -> Result<HashMap<String, String>, ConfigError> {
    let parsed: HashMap<String, OwnAppCredential> = serde_json::from_str(text)
        .map_err(|_| ConfigError::Invalid("CONNECT_OWN_APP_CREDENTIALS"))?;
    let mut keys = HashMap::new();
    for (id, credential) in parsed {
        let prefix = id.to_ascii_uppercase();
        let retired: Vec<_> = credential
            .retired
            .into_iter()
            .map(|old| serde_json::json!({"id": old.client_id, "secret": old.client_secret}))
            .collect();
        keys.insert(
            format!("{prefix}_RETIRED_CLIENTS"),
            serde_json::Value::Array(retired).to_string(),
        );
        keys.insert(format!("{prefix}_CLIENT_ID"), credential.client_id);
        keys.insert(format!("{prefix}_CLIENT_SECRET"), credential.client_secret);
    }
    Ok(keys)
}

/// Reads one config key by name.
type KeyLookup = Box<dyn Fn(&str) -> Option<String>>;

/// The per-app own-app keys from before `CONNECT_OWN_APP_CREDENTIALS`, read
/// like every other key: from `secrets` (`APP_SECRETS_JSON`) alone when it is
/// present, else from the process environment. Read only for an app that key
/// lacks, so in steady state never; a name read from the process environment
/// is leaked once, at startup. Goes, with infra's per-app keys, once the
/// rollback baseline image reads `CONNECT_OWN_APP_CREDENTIALS`.
fn legacy_lookup(secrets: Option<String>) -> KeyLookup {
    match secrets {
        Some(raw) => {
            // `macro_config` already refused a malformed `APP_SECRETS_JSON`.
            let values: HashMap<String, serde_json::Value> =
                serde_json::from_str(&raw).unwrap_or_default();
            Box::new(move |key| {
                values.get(key).map(|value| match value {
                    serde_json::Value::String(text) => text.clone(),
                    other => other.to_string(),
                })
            })
        }
        None => Box::new(|key| macro_env_var::maybe_read_env(String::leak(key.to_owned()))),
    }
}

pub struct Config {
    pub apps: &'static [App],
    pub vendor_mocks: Option<crate::vendor_mocks::VendorMocks>,
    pub port: u16,
    pub database_url: String,
    pub kms_key_id: Option<String>,
    pub local_wrapping_key: Option<zeroize::Zeroizing<String>>,
    pub public_url: url::Url,
    pub legacy_host: Option<LegacyHost>,
    pub own_apps: HashMap<String, Client>,
    /// Earlier clients of Connect's own apps, whose grants still refresh
    /// with them (`<ID>_RETIRED_CLIENTS`).
    pub retired_own_apps: HashMap<String, Vec<Client>>,
    pub customers: Vec<SeedCustomer>,
    pub admin_email_from: Option<String>,
    pub operator_key_hashes: Vec<[u8; 32]>,
    /// The second factor on `/admin` and `/v1/operator/*`. Without it neither
    /// exists: an admin interface never runs on one factor.
    pub admin_totp: Option<Arc<connect_admin::domain::totp::Totp>>,
    /// How many companies may sign themselves up in 24 hours. `None`: signup
    /// is closed and its routes answer 404.
    pub signup_daily_limit: Option<u32>,
    /// The other deployment that uses this one's vendor apps where a revoke
    /// ends the vendor user's whole grant (`revokes = "grant"`): dev shares
    /// Google's project, Slack's and Meta's apps with prod and can't see
    /// prod's connections, so it never sends those revokes.
    pub whole_grants_shared_with: Option<String>,
}

/// A customer declared in deploy config (`CONNECT_CUSTOMERS`, a JSON array),
/// seeded at startup so no one runs the CLI against a deployed database.
pub struct SeedCustomer {
    pub name: String,
    pub key: CustomerApiKey,
    pub origins: Vec<String>,
}

#[derive(Deserialize)]
pub struct SeedCustomerText {
    name: String,
    key: String,
    origins: Vec<String>,
}

pub fn parse_customers(text: &str) -> Result<Vec<SeedCustomer>, ConfigError> {
    let invalid = || ConfigError::Invalid("CONNECT_CUSTOMERS");
    let entries: Vec<SeedCustomerText> = serde_json::from_str(text).map_err(|_| invalid())?;
    entries
        .into_iter()
        .map(|entry| {
            if entry.name.is_empty()
                || entry
                    .origins
                    .iter()
                    .any(|origin| validate_origin(origin).is_err())
            {
                return Err(invalid());
            }
            Ok(SeedCustomer {
                name: entry.name,
                key: CustomerApiKey::new(entry.key).map_err(|_| invalid())?,
                origins: entry.origins,
            })
        })
        .collect()
}

impl Config {
    /// What `load` does once the environment is read: parse and check every
    /// value. `legacy` reads an own-app key that `CONNECT_OWN_APP_CREDENTIALS`
    /// lacks.
    pub fn from_env(
        env: ConnectEnv,
        all_apps: &'static [App],
        legacy: impl Fn(&str) -> Option<String>,
    ) -> Result<Self, ConfigError> {
        let public_url = parse_public_url(&env.connect_public_url)?;
        let vendor_mocks = env
            .connect_vendor_mocks
            .as_deref()
            .map(|path| crate::vendor_mocks::VendorMocks::load(std::path::Path::new(path)))
            .transpose()?;
        let apps = match &vendor_mocks {
            Some(mocks) => {
                validate_mock_mode(
                    env.connect_kms_key_id.as_deref(),
                    &public_url,
                    env.connect_preview_apps.as_deref(),
                )?;
                mocks.apps(all_apps)
            }
            None => apply_preview(all_apps, env.connect_preview_apps.as_deref())?,
        };
        let (own_apps, retired_own_apps) = match &vendor_mocks {
            Some(mocks) => (mocks.own_apps(apps), HashMap::new()),
            None => {
                let credentials = env
                    .connect_own_app_credentials
                    .as_deref()
                    .filter(|text| !text.is_empty())
                    .map(own_app_credential_keys)
                    .transpose()?
                    .unwrap_or_default();
                let lookup = |key: &str| credentials.get(key).cloned().or_else(|| legacy(key));
                (
                    load_own_apps(apps, lookup)?,
                    load_retired_own_apps(apps, lookup)?,
                )
            }
        };
        let config = Self {
            apps,
            vendor_mocks,
            port: env.port,
            database_url: env.database_url,
            kms_key_id: env.connect_kms_key_id.as_deref().map(str::to_owned),
            local_wrapping_key: env
                .connect_local_wrapping_key
                .as_deref()
                .map(|value| zeroize::Zeroizing::new(value.to_owned())),
            public_url,
            legacy_host: env
                .connect_legacy_public_url
                .as_deref()
                .map(|text| {
                    Ok::<_, ConfigError>(LegacyHost {
                        url: parse_public_url(text)?,
                        callback_apps: env
                            .connect_legacy_callback_apps
                            .as_deref()
                            .unwrap_or_default()
                            .split(',')
                            .filter(|id| !id.is_empty())
                            .map(str::to_owned)
                            .collect(),
                    })
                })
                .transpose()?,
            own_apps,
            retired_own_apps,
            customers: env
                .connect_customers
                .as_deref()
                .map(parse_customers)
                .transpose()?
                .unwrap_or_default(),
            admin_email_from: env
                .connect_admin_email_from
                .as_deref()
                .filter(|from| !from.is_empty())
                .map(str::to_owned),
            operator_key_hashes: env
                .connect_operator_key_hashes
                .as_deref()
                .map(|text| {
                    connect_admin::domain::operator::parse_operator_key_hashes(text)
                        .map_err(|_| ConfigError::Invalid("CONNECT_OPERATOR_KEY_HASHES"))
                })
                .transpose()?
                .unwrap_or_default(),
            admin_totp: env
                .connect_admin_totp_secret
                .as_deref()
                .filter(|secret| !secret.is_empty())
                .map(|secret| {
                    connect_admin::domain::totp::Totp::from_base32(secret)
                        .map(Arc::new)
                        .map_err(|_| ConfigError::Invalid("CONNECT_ADMIN_TOTP_SECRET"))
                })
                .transpose()?,
            // Unset or 0 keeps signup closed.
            signup_daily_limit: env
                .connect_signup_daily_limit
                .as_deref()
                .filter(|limit| !limit.is_empty())
                .map(|limit| {
                    limit
                        .parse::<u32>()
                        .map_err(|_| ConfigError::Invalid("CONNECT_SIGNUP_DAILY_LIMIT"))
                })
                .transpose()?
                .filter(|limit| *limit > 0),
            whole_grants_shared_with: env
                .connect_whole_grants_shared_with
                .as_deref()
                .filter(|other| !other.is_empty())
                .map(str::to_owned),
        };
        // A company that signs itself up must prove its email, so open signup
        // needs a way to mail it.
        if config.signup_daily_limit.is_some() && config.admin_email_from.is_none() {
            return Err(ConfigError::Missing("CONNECT_ADMIN_EMAIL_FROM"));
        }
        Ok(config)
    }
}

pub fn validate_mock_mode(
    kms_key_id: Option<&str>,
    public_url: &url::Url,
    preview_apps: Option<&str>,
) -> Result<(), ConfigError> {
    if kms_key_id.is_some() {
        return Err(ConfigError::Invalid("CONNECT_KMS_KEY_ID"));
    }
    if !crate::vendor_mocks::loopback_host(public_url) {
        return Err(ConfigError::Invalid("CONNECT_PUBLIC_URL"));
    }
    if preview_apps.is_some() {
        return Err(ConfigError::Invalid("CONNECT_PREVIEW_APPS"));
    }
    Ok(())
}

pub fn parse_public_url(text: &str) -> Result<url::Url, ConfigError> {
    let invalid = || ConfigError::Invalid("CONNECT_PUBLIC_URL");
    let url = url::Url::parse(text).map_err(|_| invalid())?;
    if validate_origin(&url.origin().ascii_serialization()).is_err()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid());
    }
    Ok(url)
}

/// Pending apps this deployment serves as live, from `CONNECT_PREVIEW_APPS`
/// (comma-separated ids), so dev runs a real consent before an app goes live
/// everywhere. An id that isn't a pending app is a config error.
pub fn apply_preview(
    apps: &'static [App],
    text: Option<&str>,
) -> Result<&'static [App], ConfigError> {
    let ids: HashSet<&str> = text
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .collect();
    if ids.is_empty() {
        return Ok(apps);
    }
    let pending = |id: &&str| {
        apps.iter()
            .any(|app| app.id.as_str() == *id && app.status == Status::Pending)
    };
    if !ids.iter().all(pending) {
        return Err(ConfigError::Invalid("CONNECT_PREVIEW_APPS"));
    }
    let mut previewed = apps.to_vec();
    for app in &mut previewed {
        if ids.contains(app.id.as_str()) {
            app.status = Status::Live;
        }
    }
    Ok(Vec::leak(previewed))
}

/// A live app that needs a Connect OAuth app's credentials.
pub fn uses_own_app(app: &App) -> bool {
    app.status == Status::Live
        && (app.client_registration == ClientRegistration::OwnApp || app.api.is_some())
}

pub fn load_own_apps(
    apps: &[App],
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<HashMap<String, Client>, ConfigError> {
    let mut clients = HashMap::new();
    for app in apps.iter().filter(|app| uses_own_app(app)) {
        let prefix = app.id.as_str().to_ascii_uppercase();
        let id = lookup(&format!("{prefix}_CLIENT_ID"));
        let secret = lookup(&format!("{prefix}_CLIENT_SECRET"));
        let (Some(id), Some(secret)) = (id, secret) else {
            return Err(ConfigError::Invalid("own-app client credentials"));
        };
        if id.is_empty() || secret.is_empty() {
            return Err(ConfigError::Invalid("own-app client credentials"));
        }
        clients.insert(
            app.id.as_str().to_owned(),
            Client {
                id,
                secret: Some(zeroize::Zeroizing::new(secret)),
                kind: ClientRegistration::OwnApp,
            },
        );
    }
    Ok(clients)
}

/// One retired client in `<ID>_RETIRED_CLIENTS`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RetiredClientText {
    id: String,
    secret: String,
}

/// The earlier clients of each live own app that names some in
/// `<ID>_RETIRED_CLIENTS`, a JSON array of `{"id", "secret"}`: an app moved
/// to a new client keeps refreshing the grants its old one minted. Optional;
/// a value that doesn't parse, or names a blank or the current client, stops
/// startup.
pub fn load_retired_own_apps(
    apps: &[App],
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<HashMap<String, Vec<Client>>, ConfigError> {
    let invalid = || ConfigError::Invalid("own-app retired clients");
    let mut retired = HashMap::new();
    for app in apps.iter().filter(|app| uses_own_app(app)) {
        let prefix = app.id.as_str().to_ascii_uppercase();
        let Some(text) = lookup(&format!("{prefix}_RETIRED_CLIENTS")) else {
            continue;
        };
        let current = lookup(&format!("{prefix}_CLIENT_ID"));
        let clients: Vec<RetiredClientText> = serde_json::from_str(&text).map_err(|_| invalid())?;
        if clients.iter().any(|client| {
            client.id.is_empty()
                || client.secret.is_empty()
                || current.as_deref() == Some(client.id.as_str())
        }) {
            return Err(invalid());
        }
        if clients.is_empty() {
            continue;
        }
        retired.insert(
            app.id.as_str().to_owned(),
            clients
                .into_iter()
                .map(|client| Client {
                    id: client.id,
                    secret: Some(zeroize::Zeroizing::new(client.secret)),
                    kind: ClientRegistration::OwnApp,
                })
                .collect(),
        );
    }
    Ok(retired)
}

/// The service's config: every key it reads, the own-app credentials of the
/// apps it serves live (which depend on `CONNECT_PREVIEW_APPS` and
/// `CONNECT_VENDOR_MOCKS`), parsed and checked. Loaded once, at startup.
pub fn load(apps: &'static [App]) -> Result<Config, ConfigError> {
    let env: ConnectEnv = macro_config::ConfigLoader::load()?;
    let mocks_path = env.connect_vendor_mocks.clone();
    let legacy = legacy_lookup(macro_env_var::maybe_read_env("APP_SECRETS_JSON"));
    let config = Config::from_env(env, apps, legacy)?;
    if let Some(path) = mocks_path {
        tracing::info!(
            "vendor mocks: {} apps served from {}",
            config.apps.len(),
            path
        );
    }
    Ok(config)
}

#[cfg(test)]
mod test;
