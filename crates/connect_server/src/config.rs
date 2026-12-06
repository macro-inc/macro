//! The service's config, from its environment.

use connect_connections::domain::oauth::{Client, LegacyHost};
use connect_core::domain::{CustomerApiKey, models::validate_origin};
use connect_platform::ConfigLoader;
use connect_registry::{App, ClientRegistration, Status};
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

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

pub fn parse_customers(text: &str) -> Result<Vec<SeedCustomer>, connect_platform::ConfigError> {
    let invalid = || connect_platform::ConfigError::Invalid("CONNECT_CUSTOMERS");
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
    fn load(
        source: &ConfigLoader,
        all_apps: &'static [App],
    ) -> Result<Self, connect_platform::ConfigError> {
        let public_url_text: String = source.required("CONNECT_PUBLIC_URL")?;
        let public_url = parse_public_url(&public_url_text)?;
        let vendor_mocks = source
            .optional("CONNECT_VENDOR_MOCKS")
            .map(|path| crate::vendor_mocks::VendorMocks::load(std::path::Path::new(path)))
            .transpose()?;
        let apps = match &vendor_mocks {
            Some(mocks) => {
                validate_mock_mode(
                    source.optional("CONNECT_KMS_KEY_ID"),
                    &public_url,
                    source.optional("CONNECT_PREVIEW_APPS"),
                )?;
                mocks.apps(all_apps)
            }
            None => apply_preview(all_apps, source.optional("CONNECT_PREVIEW_APPS"))?,
        };
        let own_apps = match &vendor_mocks {
            Some(mocks) => mocks.own_apps(apps),
            None => load_own_apps(apps, |key| source.optional(key).map(str::to_owned))?,
        };
        let retired_own_apps = match &vendor_mocks {
            Some(_) => HashMap::new(),
            None => load_retired_own_apps(apps, |key| source.optional(key).map(str::to_owned))?,
        };
        let config = Self {
            apps,
            vendor_mocks,
            port: source.with_default("PORT", 8080_u16)?,
            database_url: source.required("DATABASE_URL")?,
            kms_key_id: source.optional("CONNECT_KMS_KEY_ID").map(str::to_owned),
            local_wrapping_key: source
                .optional("CONNECT_LOCAL_WRAPPING_KEY")
                .map(|value| zeroize::Zeroizing::new(value.to_owned())),
            public_url,
            legacy_host: source
                .optional("CONNECT_LEGACY_PUBLIC_URL")
                .map(|text| {
                    Ok::<_, connect_platform::ConfigError>(LegacyHost {
                        url: parse_public_url(text)?,
                        callback_apps: source
                            .optional("CONNECT_LEGACY_CALLBACK_APPS")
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
            customers: source
                .optional("CONNECT_CUSTOMERS")
                .map(parse_customers)
                .transpose()?
                .unwrap_or_default(),
            admin_email_from: source
                .optional("CONNECT_ADMIN_EMAIL_FROM")
                .filter(|from| !from.is_empty())
                .map(str::to_owned),
            operator_key_hashes: source
                .optional("CONNECT_OPERATOR_KEY_HASHES")
                .map(|text| {
                    connect_admin::domain::operator::parse_operator_key_hashes(text).map_err(|_| {
                        connect_platform::ConfigError::Invalid("CONNECT_OPERATOR_KEY_HASHES")
                    })
                })
                .transpose()?
                .unwrap_or_default(),
            admin_totp: source
                .optional("CONNECT_ADMIN_TOTP_SECRET")
                .filter(|secret| !secret.is_empty())
                .map(|secret| {
                    connect_admin::domain::totp::Totp::from_base32(secret)
                        .map(Arc::new)
                        .map_err(|_| {
                            connect_platform::ConfigError::Invalid("CONNECT_ADMIN_TOTP_SECRET")
                        })
                })
                .transpose()?,
            // Unset or 0 keeps signup closed.
            signup_daily_limit: source
                .optional("CONNECT_SIGNUP_DAILY_LIMIT")
                .filter(|limit| !limit.is_empty())
                .map(|limit| {
                    limit.parse::<u32>().map_err(|_| {
                        connect_platform::ConfigError::Invalid("CONNECT_SIGNUP_DAILY_LIMIT")
                    })
                })
                .transpose()?
                .filter(|limit| *limit > 0),
            whole_grants_shared_with: source
                .optional("CONNECT_WHOLE_GRANTS_SHARED_WITH")
                .filter(|other| !other.is_empty())
                .map(str::to_owned),
        };
        // A company that signs itself up must prove its email, so open signup
        // needs a way to mail it.
        if config.signup_daily_limit.is_some() && config.admin_email_from.is_none() {
            return Err(connect_platform::ConfigError::Missing(
                "CONNECT_ADMIN_EMAIL_FROM",
            ));
        }
        Ok(config)
    }
}

pub fn validate_mock_mode(
    kms_key_id: Option<&str>,
    public_url: &url::Url,
    preview_apps: Option<&str>,
) -> Result<(), connect_platform::ConfigError> {
    if kms_key_id.is_some() {
        return Err(connect_platform::ConfigError::Invalid("CONNECT_KMS_KEY_ID"));
    }
    if !crate::vendor_mocks::loopback_host(public_url) {
        return Err(connect_platform::ConfigError::Invalid("CONNECT_PUBLIC_URL"));
    }
    if preview_apps.is_some() {
        return Err(connect_platform::ConfigError::Invalid(
            "CONNECT_PREVIEW_APPS",
        ));
    }
    Ok(())
}

pub fn parse_public_url(text: &str) -> Result<url::Url, connect_platform::ConfigError> {
    let invalid = || connect_platform::ConfigError::Invalid("CONNECT_PUBLIC_URL");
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
) -> Result<&'static [App], connect_platform::ConfigError> {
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
        return Err(connect_platform::ConfigError::Invalid(
            "CONNECT_PREVIEW_APPS",
        ));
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
) -> Result<HashMap<String, Client>, connect_platform::ConfigError> {
    let mut clients = HashMap::new();
    for app in apps.iter().filter(|app| uses_own_app(app)) {
        let prefix = app.id.as_str().to_ascii_uppercase();
        let id = lookup(&format!("{prefix}_CLIENT_ID"));
        let secret = lookup(&format!("{prefix}_CLIENT_SECRET"));
        let (Some(id), Some(secret)) = (id, secret) else {
            return Err(connect_platform::ConfigError::Invalid(
                "own-app client credentials",
            ));
        };
        if id.is_empty() || secret.is_empty() {
            return Err(connect_platform::ConfigError::Invalid(
                "own-app client credentials",
            ));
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
) -> Result<HashMap<String, Vec<Client>>, connect_platform::ConfigError> {
    let invalid = || connect_platform::ConfigError::Invalid("own-app retired clients");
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
/// `CONNECT_VENDOR_MOCKS`, read first), parsed and checked. Returns the
/// loader too, for telemetry.
pub fn load(apps: &'static [App]) -> Result<(Config, ConfigLoader), connect_platform::ConfigError> {
    let mut keys: Vec<String> = [
        "DATABASE_URL",
        "CONNECT_KMS_KEY_ID",
        "CONNECT_LOCAL_WRAPPING_KEY",
        "CONNECT_PUBLIC_URL",
        "CONNECT_LEGACY_PUBLIC_URL",
        "CONNECT_LEGACY_CALLBACK_APPS",
        "CONNECT_CUSTOMERS",
        "CONNECT_ADMIN_EMAIL_FROM",
        "CONNECT_OPERATOR_KEY_HASHES",
        "CONNECT_ADMIN_TOTP_SECRET",
        "CONNECT_SIGNUP_DAILY_LIMIT",
        "CONNECT_PREVIEW_APPS",
        "CONNECT_VENDOR_MOCKS",
        "PORT",
        "OTEL_EXPORTER_OTLP_TRACES_ENDPOINT",
        "OTEL_EXPORTER_OTLP_ENDPOINT",
        "OTEL_SERVICE_NAME",
        "RUST_LOG",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let initial = ConfigLoader::load(&["CONNECT_PREVIEW_APPS", "CONNECT_VENDOR_MOCKS"])?;
    if initial.optional("CONNECT_VENDOR_MOCKS").is_none() {
        let previewed = apply_preview(apps, initial.optional("CONNECT_PREVIEW_APPS"))?;
        for app in previewed.iter().filter(|app| uses_own_app(app)) {
            let prefix = app.id.as_str().to_ascii_uppercase();
            keys.push(format!("{prefix}_CLIENT_ID"));
            keys.push(format!("{prefix}_CLIENT_SECRET"));
        }
    }
    let key_refs: Vec<&str> = keys.iter().map(String::as_str).collect();
    let source = ConfigLoader::load(&key_refs)?;
    let config = Config::load(&source, apps)?;
    Ok((config, source))
}
