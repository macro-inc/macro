//! HTTP API for the embedded Macro Connect registry and customer connections.

mod accounts;
mod admin;
mod catalog_page;
mod customer_clients;
mod domain;
mod email_verification;
mod funnel;
mod mcp;
mod outbound;
mod security;
mod signup;
mod site;
mod slack_home;
#[cfg(test)]
mod test_support;
mod vendor_mocks;

use accounts::ApiKeyId;
use axum::{
    Form, Json, Router,
    extract::{Path, Query, Request, State},
    http::{StatusCode, header},
    middleware::{self, Next},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use clap::{Parser, Subcommand};
use connect_client::wire::{
    self, AppConnectionsSummary, CatalogEntry, ConnectSessionRequest, ConnectSessionResponse,
    Connection, ConnectionStatus, ConnectionsPage, ConnectionsSummary, DeleteResponse,
    ErrorResponse, ListedConnection, ListedUser, McpErrorResponse, OAuthClient, OrgSetup,
    TokenResponse, UsersPage,
};
use connect_platform::{ConfigLoader, Telemetry, http_trace_layer, load_aws_config};
use connect_registry::{Access, App, ClientRegistration, Connector, Status, all_apps};
use domain::oauth::{
    ApiKeySetup, Client, CustomerAppSetup, LegacyHost, OAuthService, RequiredOrgSetup,
    TenantClientSetup, TenantSetup, is_client_partition,
    set_redirect_origins as update_redirect_origins, validate_origin,
};
use domain::{
    ConnectionStatus as DomainConnectionStatus, CustomerApiKey, Error, GrantCipher, Service,
};
use outbound::{EnvelopeCipher, KmsKeyWrapper, LocalKeyWrapper, MIGRATOR, PostgresRepository};
use outbound::{
    autodesk::AutodeskApi, google_drive::GoogleDriveApi, google_rest::GoogleApis,
    highlevel::HighLevelApi, mcp::VendorMcp, oauth::VendorOAuth, ses::SesMailer, slack::SlackApi,
};
use serde::{Deserialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use sqlx::postgres::PgPoolOptions;
use std::time::Duration;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use tokio::net::TcpListener;
use utoipa::{
    Modify, OpenApi,
    openapi::security::{Http, HttpAuthScheme, SecurityScheme},
};

struct Config {
    apps: &'static [App],
    vendor_mocks: Option<vendor_mocks::VendorMocks>,
    port: u16,
    database_url: String,
    kms_key_id: Option<String>,
    local_wrapping_key: Option<zeroize::Zeroizing<String>>,
    public_url: url::Url,
    legacy_host: Option<LegacyHost>,
    own_apps: HashMap<String, Client>,
    /// Earlier clients of Connect's own apps, whose grants still refresh
    /// with them (`<ID>_RETIRED_CLIENTS`).
    retired_own_apps: HashMap<String, Vec<Client>>,
    customers: Vec<SeedCustomer>,
    admin_email_from: Option<String>,
    operator_key_hashes: Vec<[u8; 32]>,
    /// The second factor on `/admin` and `/v1/operator/*`. Without it neither
    /// exists: an admin interface never runs on one factor.
    admin_totp: Option<Arc<connect_platform::Totp>>,
    /// How many companies may sign themselves up in 24 hours. `None`: signup
    /// is closed and its routes answer 404.
    signup_daily_limit: Option<u32>,
    /// The other deployment that uses this one's vendor apps where a revoke
    /// ends the vendor user's whole grant (`revokes = "grant"`): dev shares
    /// Google's project, Slack's and Meta's apps with prod and can't see
    /// prod's connections, so it never sends those revokes.
    whole_grants_shared_with: Option<String>,
}

/// A customer declared in deploy config (`CONNECT_CUSTOMERS`, a JSON array),
/// seeded at startup so no one runs the CLI against a deployed database.
struct SeedCustomer {
    name: String,
    key: CustomerApiKey,
    origins: Vec<String>,
}

#[derive(Deserialize)]
struct SeedCustomerText {
    name: String,
    key: String,
    origins: Vec<String>,
}

fn parse_customers(text: &str) -> Result<Vec<SeedCustomer>, connect_platform::ConfigError> {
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

/// `CONNECT_OPERATOR_KEY_HASHES`: the lowercase hex SHA-256 of each operator
/// key, comma-separated. `mint-operator-key` prints a key and its hash.
fn parse_operator_key_hashes(text: &str) -> Result<Vec<[u8; 32]>, connect_platform::ConfigError> {
    let invalid = || connect_platform::ConfigError::Invalid("CONNECT_OPERATOR_KEY_HASHES");
    let nibble = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    text.split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            let mut hash = [0_u8; 32];
            if entry.len() != 64 {
                return Err(invalid());
            }
            for (byte, pair) in hash.iter_mut().zip(entry.as_bytes().chunks(2)) {
                *byte = nibble(pair[0]).ok_or_else(invalid)? << 4
                    | nibble(pair[1]).ok_or_else(invalid)?;
            }
            Ok(hash)
        })
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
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
            .map(|path| vendor_mocks::VendorMocks::load(std::path::Path::new(path)))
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
                .map(parse_operator_key_hashes)
                .transpose()?
                .unwrap_or_default(),
            admin_totp: source
                .optional("CONNECT_ADMIN_TOTP_SECRET")
                .filter(|secret| !secret.is_empty())
                .map(|secret| {
                    connect_platform::Totp::from_base32(secret)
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

fn validate_mock_mode(
    kms_key_id: Option<&str>,
    public_url: &url::Url,
    preview_apps: Option<&str>,
) -> Result<(), connect_platform::ConfigError> {
    if kms_key_id.is_some() {
        return Err(connect_platform::ConfigError::Invalid("CONNECT_KMS_KEY_ID"));
    }
    if !vendor_mocks::loopback_host(public_url) {
        return Err(connect_platform::ConfigError::Invalid("CONNECT_PUBLIC_URL"));
    }
    if preview_apps.is_some() {
        return Err(connect_platform::ConfigError::Invalid(
            "CONNECT_PREVIEW_APPS",
        ));
    }
    Ok(())
}

fn parse_public_url(text: &str) -> Result<url::Url, connect_platform::ConfigError> {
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
fn apply_preview(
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
fn uses_own_app(app: &App) -> bool {
    app.status == Status::Live
        && (app.client_registration == ClientRegistration::OwnApp || app.api.is_some())
}

fn load_own_apps(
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
fn load_retired_own_apps(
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

#[derive(Deserialize)]
struct CallbackQuery {
    state: Option<String>,
    code: Option<String>,
    error: Option<String>,
    iss: Option<String>,
}

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    CreateCustomer {
        name: String,
        #[arg(long = "redirect-origin", required = true)]
        redirect_origin: Vec<String>,
    },
    SetRedirectOrigins {
        customer_id: uuid::Uuid,
        #[arg(required = true)]
        origins: Vec<String>,
    },
    /// Prints a new operator key, then the hash to add to
    /// `CONNECT_OPERATOR_KEY_HASHES`. Touches no config and no database.
    MintOperatorKey,
    /// Prints a new base32 TOTP secret for `CONNECT_ADMIN_TOTP_SECRET`.
    MintTotpSecret,
    /// Reads a base32 TOTP secret from stdin and prints its current code: the
    /// operator API's `x-connect-operator-otp`, or `/admin`'s authenticator code.
    TotpCode,
}

#[derive(Clone)]
struct AppState {
    apps: &'static [App],
    service: Arc<Service>,
    oauth: Arc<OAuthService>,
    mcp_http: VendorMcp,
    google_drive: GoogleDriveApi,
    google_apis: GoogleApis,
    slack: SlackApi,
    autodesk: AutodeskApi,
    highlevel: HighLevelApi,
    admin: Option<Arc<admin::Admin>>,
    /// Connect's outgoing mail: verification links for self-serve customers.
    mailer: Option<Arc<dyn admin::Mailer>>,
    /// Signups allowed in 24 hours; `None` closes signup.
    signup_daily_limit: Option<u32>,
}

struct SecurityAddon;
impl Modify for SecurityAddon {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        if let Some(components) = openapi.components.as_mut() {
            components.add_security_scheme(
                "customer_key",
                SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
            );
            components.add_security_scheme(
                "operator_key",
                SecurityScheme::Http(
                    utoipa::openapi::security::HttpBuilder::new()
                        .scheme(HttpAuthScheme::Bearer)
                        .description(Some(
                            "An operator key, and its second factor: the current TOTP code in the x-connect-operator-otp header",
                        ))
                        .build(),
                ),
            );
        }
    }
}

#[derive(OpenApi)]
#[openapi(
    paths(
        health,
        catalog,
        catalog_app,
        icon,
        list_connections,
        list_customer_connections,
        list_users,
        connections_summary,
        delete_connection,
        export_token,
        create_connect_session,
        authorize_connect,
        save_connect_form,
        client_metadata,
        partition_client_metadata,
        oauth_callback,
        mcp::proxy,
        accounts::get_account,
        accounts::update_account,
        accounts::list_keys,
        accounts::create_key,
        accounts::revoke_key,
        accounts::get_usage,
        accounts::operator_create_customer,
        accounts::operator_list_customers,
        accounts::operator_get_customer,
        accounts::operator_update_customer,
        accounts::operator_create_key,
        accounts::operator_revoke_key,
        accounts::operator_get_usage,
        funnel::operator_funnel,
        signup::signup,
        email_verification::resend,
        customer_clients::set_client,
        customer_clients::list_clients,
        customer_clients::delete_client
    ),
    components(schemas(CatalogEntry, OrgSetup, wire::ApiAuth, wire::CatalogStatus, wire::ClientRegistration, Connection, ConnectionStatus, ListedConnection, ConnectionsPage, ListedUser, UsersPage, AppConnectionsSummary, ConnectionsSummary, TokenResponse, DeleteResponse, ErrorResponse, McpErrorResponse, ConnectSessionRequest, ConnectSessionResponse, wire::Account, wire::CustomerStatus, wire::UpdateAccountRequest, wire::ApiKey, wire::CreateKeyRequest, wire::CreatedApiKey, wire::Usage, wire::KeyUsage, wire::DayUsage, wire::CurrentPeriod, wire::OperatorCustomer, wire::OperatorCustomerDetail, wire::CreateCustomerRequest, wire::CreatedCustomer, wire::UpdateCustomerRequest, wire::SignupRequest, wire::SignedUp, wire::SetCustomerClientRequest, wire::CustomerClient, domain::funnel::FunnelReport, domain::funnel::StepCount, domain::funnel::FunnelAttempt, domain::funnel::AttemptStep)),
    modifiers(&SecurityAddon)
)]
struct ApiDoc;

#[utoipa::path(get, path = "/health", responses((status = 200, description = "Service is ready")))]
async fn health() -> StatusCode {
    StatusCode::OK
}

fn catalog_entry(state: &AppState, app: &App) -> CatalogEntry {
    CatalogEntry {
        id: app.id.as_str().to_owned(),
        name: app.name.clone(),
        description: app.description.clone(),
        access: app
            .access
            .iter()
            .map(|access| match access {
                Access::Mcp => "mcp".to_owned(),
                Access::Api => "api".to_owned(),
            })
            .collect(),
        status: match app.status {
            Status::Live => wire::CatalogStatus::Live,
            Status::Pending => wire::CatalogStatus::Pending,
        },
        connector: match app.connector {
            Connector::VendorMcp => wire::Connector::VendorMcp,
            Connector::Api => wire::Connector::Api,
        },
        client_registration: match app.client_registration {
            ClientRegistration::Cimd => wire::ClientRegistration::Cimd,
            ClientRegistration::Dcr => wire::ClientRegistration::Dcr,
            ClientRegistration::OwnApp => wire::ClientRegistration::OwnApp,
            ClientRegistration::ApiKey => wire::ClientRegistration::ApiKey,
            ClientRegistration::CustomerApp => wire::ClientRegistration::CustomerApp,
        },
        customer_app: app.customer_app,
        oauth_client: match app.client_registration {
            ClientRegistration::OwnApp => Some(OAuthClient::ManagedOauthApp),
            ClientRegistration::Cimd | ClientRegistration::Dcr => Some(OAuthClient::Dcr),
            ClientRegistration::ApiKey | ClientRegistration::CustomerApp => None,
        },
        scopes: app.scopes.clone(),
        api_scopes: app
            .api
            .as_ref()
            .map_or_else(Vec::new, |api| api.scopes.clone()),
        api_auth: app.access.contains(&Access::Api).then(|| {
            if app.api_key.is_some() {
                wire::ApiAuth::ApiKey
            } else {
                wire::ApiAuth::Oauth
            }
        }),
        probed: app.probed,
        mcp_url: app.mcp_url.clone(),
        icon_url: app.icon_svg.map(|icon| {
            format!(
                "{}/v1/catalog/{}/icon.svg?v={}",
                state.oauth.public_path(),
                app.id,
                icon_version(icon)
            )
        }),
        pipedream_app_slugs: app.pipedream_app_slugs.clone(),
        org_setup: app.org_setup.as_ref().map(|setup| OrgSetup {
            summary: setup.summary.clone(),
            steps: setup.steps.clone(),
            settings_url: setup.settings_url.clone(),
            required: setup.required,
            allowlist_url: setup.allowlist.map(|kind| state.oauth.allowlist_url(kind)),
        }),
    }
}

#[derive(Deserialize)]
struct CatalogQuery {
    status: Option<String>,
    access: Option<String>,
    client_registration: Option<String>,
}

/// A filter value in the registry's own spelling, or the given 400 code.
fn catalog_filter<T: DeserializeOwned>(
    text: &str,
    invalid: &'static str,
) -> Result<T, (StatusCode, Json<ErrorResponse>)> {
    serde_json::from_value(serde_json::Value::from(text))
        .map_err(|_| api_error(Error::InvalidRequest(invalid)))
}

#[utoipa::path(
    get,
    path = "/v1/catalog",
    params(
        ("status" = Option<String>, Query, description = "live (default), pending, or all"),
        ("access" = Option<String>, Query, description = "mcp or api"),
        ("client_registration" = Option<String>, Query, description = "cimd, dcr, own_app, api_key, or customer_app")
    ),
    responses(
        (status = 200, body = [CatalogEntry]),
        (status = 400, body = ErrorResponse, description = "invalid_status, invalid_access, or invalid_client_registration")
    )
)]
async fn catalog(
    State(state): State<AppState>,
    Query(query): Query<CatalogQuery>,
) -> Result<Json<Vec<CatalogEntry>>, (StatusCode, Json<ErrorResponse>)> {
    let status: Option<Status> = match query.status.as_deref().unwrap_or("live") {
        "all" => None,
        text => Some(catalog_filter(text, "invalid_status")?),
    };
    let access: Option<Access> = query
        .access
        .as_deref()
        .map(|text| catalog_filter(text, "invalid_access"))
        .transpose()?;
    let registration: Option<ClientRegistration> = query
        .client_registration
        .as_deref()
        .map(|text| catalog_filter(text, "invalid_client_registration"))
        .transpose()?;
    Ok(Json(
        state
            .apps
            .iter()
            .filter(|app| status.is_none_or(|status| app.status == status))
            .filter(|app| app.superseded_by.is_none())
            .filter(|app| access.is_none_or(|access| app.access.contains(&access)))
            .filter(|app| registration.is_none_or(|kind| app.client_registration == kind))
            .map(|app| catalog_entry(&state, app))
            .collect(),
    ))
}

#[utoipa::path(
    get,
    path = "/v1/catalog/{id}",
    params(("id" = String, Path, description = "Catalog app id")),
    responses(
        (status = 200, body = CatalogEntry),
        (status = 404, body = ErrorResponse, description = "not_found")
    )
)]
async fn catalog_app(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<CatalogEntry>, (StatusCode, Json<ErrorResponse>)> {
    state
        .apps
        .iter()
        .find(|app| app.id.as_str() == id)
        .map(|app| Json(catalog_entry(&state, app)))
        .ok_or_else(|| api_error(Error::NotFound))
}

/// Short content hash for the icon URL. Customers' image proxies cache by URL
/// for as long as they like, so a changed icon needs a changed URL.
fn icon_version(icon: &str) -> String {
    Sha256::digest(icon)[..6]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[utoipa::path(
    get,
    path = "/v1/catalog/{id}/icon.svg",
    params(("id" = String, Path, description = "Catalog app id")),
    responses(
        (status = 200, content_type = "image/svg+xml", body = String),
        (status = 404, description = "Unknown app or missing icon")
    )
)]
async fn icon(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<([(header::HeaderName, &'static str); 2], &'static str), StatusCode> {
    let icon = state
        .apps
        .iter()
        .find(|app| app.id.as_str() == id)
        .and_then(|app| app.icon_svg)
        .ok_or(StatusCode::NOT_FOUND)?;
    // Pages link icons with a version in the query, so a changed icon is a new URL.
    Ok((
        [
            (header::CONTENT_TYPE, "image/svg+xml"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        icon,
    ))
}

/// The apps people can connect on this deployment.
fn live_apps(state: &AppState) -> usize {
    state
        .apps
        .iter()
        .filter(|app| app.superseded_by.is_none())
        .filter(|app| catalog_entry(state, app).status == wire::CatalogStatus::Live)
        .count()
}

async fn home_page(State(state): State<AppState>) -> Html<String> {
    Html(site::home(
        state.signup_daily_limit.is_some(),
        state.oauth.public_base(),
        live_apps(&state),
    ))
}

async fn llms_txt(
    State(state): State<AppState>,
) -> ([(header::HeaderName, &'static str); 1], String) {
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        site::llms(
            state.signup_daily_limit.is_some(),
            state.oauth.public_base(),
        ),
    )
}

fn prose_page(state: &AppState, title: &str, body: &str) -> Html<String> {
    Html(site::prose(
        &format!("{title} | Macro Connect"),
        body,
        state.signup_daily_limit.is_some(),
    ))
}

/// The outcome a connect flow reports to the page it ends on.
#[derive(Deserialize)]
struct ConnectedQuery {
    status: Option<String>,
    app_id: Option<String>,
    reason: Option<String>,
}

/// Where a connect flow ends when its session named no redirect URL.
async fn connected_page(
    State(state): State<AppState>,
    Query(query): Query<ConnectedQuery>,
) -> Html<String> {
    let app = query.app_id.as_deref().map(|id| {
        state
            .apps
            .iter()
            .find(|app| app.id.as_str() == id)
            .map_or(id, |app| app.name.as_str())
    });
    Html(site::connected(
        query.status.as_deref(),
        app,
        query.reason.as_deref(),
    ))
}

async fn catalog_html(State(state): State<AppState>) -> Html<String> {
    let entries: Vec<CatalogEntry> = state
        .apps
        .iter()
        .filter(|app| app.superseded_by.is_none())
        .map(|app| catalog_entry(&state, app))
        .collect();
    Html(catalog_page::render(
        &entries,
        state.signup_daily_limit.is_some(),
    ))
}

async fn openapi() -> Json<utoipa::openapi::OpenApi> {
    Json(ApiDoc::openapi())
}

#[utoipa::path(post, path = "/v1/connect-sessions", request_body = ConnectSessionRequest, responses((status = 200, body = ConnectSessionResponse), (status = 400), (status = 401)), security(("customer_key" = [])))]
async fn create_connect_session(
    State(state): State<AppState>,
    axum::extract::Extension(customer_id): axum::extract::Extension<uuid::Uuid>,
    Json(request): Json<ConnectSessionRequest>,
) -> Result<Json<ConnectSessionResponse>, (StatusCode, Json<ErrorResponse>)> {
    let session = state
        .oauth
        .create_session(
            customer_id,
            request.external_user_id.clone(),
            request.app_id,
            request.redirect_url,
        )
        .await
        .map_err(api_error)?;
    accounts::record_session_user(&state, customer_id, &request.external_user_id).await;
    Ok(Json(ConnectSessionResponse {
        connect_url: session.connect_url,
        expires_at: session.expires_at,
    }))
}

#[utoipa::path(get, path = "/v1/connect/{token}", params(("token" = String, Path)), responses((status = 200, description = "Setup page for an app that connects through the user's own vendor app, needs the user's API key, or needs its organization's admin first"), (status = 303, description = "Redirect to vendor authorization"), (status = 400, description = "Expired-link page")))]
async fn authorize_connect(
    State(state): State<AppState>,
    Path(token): Path<String>,
    Query(query): Query<ConnectQuery>,
) -> Response {
    match state.oauth.customer_app_setup(&token).await {
        Ok(Some(setup)) => return Html(customer_app_page(&setup, None)).into_response(),
        Ok(None) => {}
        Err(error) => return connect_page_error(&state, &token, error).await,
    }
    match state.oauth.tenant_setup(&token).await {
        // Past the org setup page that follows a chosen tenant.
        Ok(Some(setup)) if query.proceed.is_some() && setup.chosen.is_some() => {}
        Ok(Some(setup)) => return Html(tenant_page(&setup, None)).into_response(),
        Ok(None) => {}
        Err(error) => return connect_page_error(&state, &token, error).await,
    }
    match state.oauth.api_key_setup(&token, false).await {
        Ok(Some(setup)) => return Html(api_key_page(&setup, None)).into_response(),
        Ok(None) => {}
        Err(error) => return connect_page_error(&state, &token, error).await,
    }
    if query.proceed.is_none() {
        match state.oauth.required_org_setup(&token).await {
            Ok(Some(setup)) => return Html(org_setup_page(&setup)).into_response(),
            Ok(None) => {}
            Err(error) => return connect_page_error(&state, &token, error).await,
        }
    }
    match state.oauth.authorize(&token).await {
        Ok(url) => Redirect::to(&url).into_response(),
        Err(error) => connect_page_error(&state, &token, error).await,
    }
}

#[derive(Deserialize)]
struct ConnectQuery {
    proceed: Option<String>,
}

/// Shown before the vendor's page, whose own error for this tells the user
/// nothing they can act on.
fn org_setup_page(setup: &RequiredOrgSetup) -> String {
    let name = html_escape(&setup.app_name);
    let summary = html_escape(&setup.setup.summary);
    let settings_url = html_escape(&setup.setup.settings_url);
    let steps: String = setup
        .setup
        .steps
        .iter()
        .map(|step| format!("<li>{}</li>", html_escape(step)))
        .collect();
    let allowlist = setup.allowlist_url.as_deref().map_or(String::new(), |url| {
        format!(
            "<p>The URL to add:</p><p><code>{}</code></p>",
            html_escape(url)
        )
    });
    let title = format!("Connect {}", setup.app_name);
    let body = format!(
        r#"<h1>Connect {name}</h1>
<p>{summary}</p>
<p>If your admin already did this, continue. Otherwise send them this:</p>
<ol>{steps}</ol>
{allowlist}
<p><a href="{settings_url}" target=_blank rel=noopener>Where to do this</a></p>
<p><a class="btn" href="?proceed=1">Continue to {name}</a></p>"#
    );
    site::bare(&title, &body)
}

fn html_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// People reach the connect URL in a browser, so an expired session gets a
/// page saying what to do, and any other failure sends them back to the
/// customer with `status=error` and the reason, so its UI stops waiting.
async fn connect_page_error(state: &AppState, token: &str, error: Error) -> Response {
    if matches!(error, Error::InvalidState) {
        return expired_connect_page();
    }
    // A consent the user reached without pasting the app's API key first
    // (another form went straight on, or a hand-made URL): ask for it.
    if matches!(error, Error::InvalidRequest("api_key_required"))
        && let Ok(Some(setup)) = state.oauth.api_key_setup(token, true).await
    {
        return Html(api_key_page(&setup, None)).into_response();
    }
    tracing::warn!(error = ?error, "connect failed before the vendor's page");
    let (status, Json(body)) = api_error(error);
    match state.oauth.connect_failed(token, &body.error).await {
        Ok(url) => Redirect::to(&url).into_response(),
        Err(_) => (status, Html(connect_failed_page())).into_response(),
    }
}

fn expired_connect_page() -> Response {
    (StatusCode::BAD_REQUEST, Html(expired_connect_page_html())).into_response()
}

fn connect_failed_page() -> String {
    site::bare(
        "Couldn't connect",
        r#"<h1>Couldn't connect</h1>
<p>Something went wrong on our side or the app's. Close this window and click Connect again in the app you came from.</p>"#,
    )
}

fn expired_connect_page_html() -> String {
    site::bare(
        "This link expired",
        r#"<h1>This link expired</h1>
<p>Connect links last 10 minutes. Close this window and click Connect again in the app you came from.</p>
<p>If you already created an app in Slack, keep it. You don't need another one: paste its Client ID and Client Secret into the new page.</p>"#,
    )
}

fn installed_page_html() -> String {
    site::bare(
        "Installed",
        r#"<h1>Installed</h1>
<p>Macro Connect is installed. There's nothing else to do on this page.</p>
<p>To use it, connect it from the AI product you work in. You'll pick the account or sub-account again there, and that product's assistant can then work with it for you.</p>
<p>Questions: support@macro.com</p>"#,
    )
}

/// The connect page's form: the user's own app, or their vendor account.
#[derive(Deserialize, utoipa::ToSchema)]
struct ConnectForm {
    #[serde(default)]
    client_id: String,
    #[serde(default)]
    client_secret: String,
    #[serde(default)]
    tenant: Option<String>,
    /// Sent with `tenant` by an admin who wants to enter the account's own
    /// client and connection, even when it has one.
    #[serde(default)]
    setup: Option<String>,
    /// The account's own MCP connection, with `client_id` and `client_secret`.
    #[serde(default)]
    connection_url: Option<String>,
    /// The user's own key for an app whose API takes only keys.
    #[serde(default)]
    api_key: Option<String>,
}

#[utoipa::path(post, path = "/v1/connect/{token}", params(("token" = String, Path)), responses((status = 200, description = "A page that goes on to vendor authorization"), (status = 400, description = "Setup page with what's wrong, or the expired-link page")))]
async fn save_connect_form(
    State(state): State<AppState>,
    Path(token): Path<String>,
    Form(form): Form<ConnectForm>,
) -> Response {
    if let Some(api_key) = &form.api_key {
        return save_api_key(&state, &token, api_key).await;
    }
    if let Some(tenant) = &form.tenant {
        return save_tenant(&state, &token, tenant, form.setup.is_some()).await;
    }
    if let Some(connection_url) = &form.connection_url {
        return save_tenant_client(&state, &token, connection_url, &form).await;
    }
    let saved = state
        .oauth
        .save_customer_app(&token, form.client_id.trim(), form.client_secret.trim())
        .await;
    match saved {
        Ok(()) => {}
        Err(Error::InvalidRequest("invalid_customer_app")) => {
            let setup = match state.oauth.customer_app_setup(&token).await {
                Ok(Some(setup)) => setup,
                Ok(None) => return expired_connect_page(),
                Err(error) => return connect_page_error(&state, &token, error).await,
            };
            let page = customer_app_page(
                &setup,
                Some(
                    "That doesn't look like a Client ID and Client Secret. Copy them from the app's Basic Information page.",
                ),
            );
            return (StatusCode::BAD_REQUEST, Html(page)).into_response();
        }
        Err(error) => return connect_page_error(&state, &token, error).await,
    }
    match state.oauth.authorize(&token).await {
        Ok(url) => onward(&url),
        Err(error) => connect_page_error(&state, &token, error).await,
    }
}

/// A submitted connect form's answer: the page that goes on to `url`.
fn onward(url: &str) -> Response {
    (
        [(header::REFERRER_POLICY, "no-referrer")],
        Html(site::onward(url)),
    )
        .into_response()
}

async fn save_tenant(state: &AppState, token: &str, tenant: &str, setup: bool) -> Response {
    match state.oauth.save_tenant(token, tenant).await {
        Ok(()) => {}
        Err(Error::InvalidRequest("invalid_tenant")) => {
            let setup = match state.oauth.tenant_setup(token).await {
                Ok(Some(setup)) => setup,
                Ok(None) => return expired_connect_page(),
                Err(error) => return connect_page_error(state, token, error).await,
            };
            let page = tenant_page(&setup, Some(tenant));
            return (StatusCode::BAD_REQUEST, Html(page)).into_response();
        }
        Err(error) => return connect_page_error(state, token, error).await,
    }
    match state.oauth.tenant_client_setup(token, setup).await {
        Ok(Some(setup)) => return Html(tenant_client_page(&setup, None)).into_response(),
        Ok(None) => {}
        Err(error) => return connect_page_error(state, token, error).await,
    }
    // The admin's steps for the account just chosen: Datadog's own site.
    match state.oauth.required_org_setup(token).await {
        Ok(Some(setup)) => return Html(org_setup_page(&setup)).into_response(),
        Ok(None) => {}
        Err(error) => return connect_page_error(state, token, error).await,
    }
    match state.oauth.authorize(token).await {
        Ok(url) => onward(&url),
        Err(error) => connect_page_error(state, token, error).await,
    }
}

/// Checks and holds the pasted key, then goes on to the vendor's consent.
/// Nothing here logs or shows the key: a refused one is pasted again.
async fn save_api_key(state: &AppState, token: &str, api_key: &str) -> Response {
    let rejected = match state.oauth.save_api_key(token, api_key).await {
        Ok(()) => None,
        Err(Error::InvalidRequest(
            reason @ ("invalid_api_key" | "api_key_refused" | "api_key_unchecked"),
        )) => Some(reason),
        Err(error) => return connect_page_error(state, token, error).await,
    };
    if let Some(reason) = rejected {
        let setup = match state.oauth.api_key_setup(token, true).await {
            Ok(Some(setup)) => setup,
            Ok(None) => return expired_connect_page(),
            Err(error) => return connect_page_error(state, token, error).await,
        };
        let label = html_escape(&setup.label);
        let error = match reason {
            "api_key_refused" => {
                format!("{label} wasn't accepted. Check it and paste it again.")
            }
            "api_key_unchecked" => "Couldn't check the key with the vendor. Try again.".to_owned(),
            _ => match &setup.prefix {
                Some(prefix) => format!(
                    "That isn't a {label}. It starts with <code>{}</code>.",
                    html_escape(prefix)
                ),
                None => format!("That isn't a {label}."),
            },
        };
        let page = api_key_page(&setup, Some(&error));
        return (StatusCode::BAD_REQUEST, Html(page)).into_response();
    }
    match state.oauth.authorize(token).await {
        Ok(url) => onward(&url),
        Err(error) => connect_page_error(state, token, error).await,
    }
}

/// Asks for the user's own key, for an app whose API takes only keys. `error`
/// is HTML, already escaped. The key is never sent back.
fn api_key_page(setup: &ApiKeySetup, error: Option<&str>) -> String {
    let name = html_escape(&setup.app_name);
    let label = html_escape(&setup.label);
    let help = html_escape(&setup.help);
    let settings_url = html_escape(&setup.settings_url);
    let error = error.map_or(String::new(), |text| format!("<p class=error>{text}</p>"));
    let title = format!("Connect {}", setup.app_name);
    let body = format!(
        r#"<h1>Connect {name}</h1>
<p>{name}'s API takes a key you create, not a sign-in. {help}</p>
<p><a href="{settings_url}" target=_blank rel=noopener>How to create one</a></p>
{error}
<form method=post>
<label>{label}<input name=api_key type=password autocomplete=off autocapitalize=off spellcheck=false required autofocus></label>
<button>Continue to {name}</button>
</form>"#
    );
    site::bare(&title, &body)
}

async fn save_tenant_client(
    state: &AppState,
    token: &str,
    connection_url: &str,
    form: &ConnectForm,
) -> Response {
    let saved = state
        .oauth
        .save_tenant_client(
            token,
            connection_url,
            form.client_id.trim(),
            form.client_secret.trim(),
        )
        .await;
    match saved {
        Ok(()) => {}
        Err(Error::InvalidRequest("invalid_tenant_client")) => {
            let setup = match state.oauth.tenant_client_setup(token, true).await {
                Ok(Some(setup)) => setup,
                Ok(None) => return expired_connect_page(),
                Err(error) => return connect_page_error(state, token, error).await,
            };
            let page = tenant_client_page(&setup, Some(connection_url));
            return (StatusCode::BAD_REQUEST, Html(page)).into_response();
        }
        Err(error) => return connect_page_error(state, token, error).await,
    }
    match state.oauth.authorize(token).await {
        Ok(url) => onward(&url),
        Err(error) => connect_page_error(state, token, error).await,
    }
}

/// Takes an account's own OAuth client and MCP connection from its admin.
/// `rejected` is the connection URL entered when what came with it wasn't
/// usable. The secret is never sent back.
fn tenant_client_page(setup: &TenantClientSetup, rejected: Option<&str>) -> String {
    let name = html_escape(&setup.app_name);
    let summary = html_escape(&setup.setup.summary);
    let mcp_url = html_escape(&setup.mcp_url);
    let steps: String = setup
        .setup
        .steps
        .iter()
        .map(|step| format!("<li>{}</li>", html_escape(step)))
        .collect();
    let allowlist = setup.allowlist_url.as_deref().map_or(String::new(), |url| {
        format!(
            "<p>The redirect URL to give {name}:</p><p><code>{}</code></p>",
            html_escape(url)
        )
    });
    let stored = setup
        .stored_client_id
        .as_deref()
        .map_or(String::new(), |id| {
            format!(
                "<p>This account connects through the client <code>{}</code> today. What you enter here replaces it once you finish signing in.</p>",
                html_escape(id)
            )
        });
    let error = rejected.map_or(String::new(), |_| {
        format!(
            "<p class=error>That didn't look right. The connection URL starts with <code>{mcp_url}/</code> and ends in the connection's id, and the identifier and secret have no spaces.</p>"
        )
    });
    let value = html_escape(rejected.unwrap_or_default());
    let title = format!("Connect {}", setup.app_name);
    let body = format!(
        r#"<h1>Connect {name}</h1>
<p>{summary}</p>
<p>If you aren't an admin, send your admin these steps and connect again once they're done. This page works for 10 minutes.</p>
{stored}
<ol>{steps}</ol>
{allowlist}
<p><a href="{settings_url}" target=_blank rel=noopener>{name}'s instructions</a></p>
{error}
<form method=post>
<label>Connection URL<input name=connection_url value="{value}" placeholder="{mcp_url}/..." autocomplete=off autocapitalize=off spellcheck=false required></label>
<label>Client identifier<input name=client_id autocomplete=off autocapitalize=off spellcheck=false required></label>
<label>Client secret<input name=client_secret type=password autocomplete=off required></label>
<button>Continue to {name}</button>
</form>"#,
        settings_url = html_escape(&setup.setup.settings_url),
    );
    site::bare(&title, &body)
}

/// Asks which vendor account to connect, for an app whose address differs per
/// account. `rejected` is what the user entered when it wasn't one.
fn tenant_page(setup: &TenantSetup, rejected: Option<&str>) -> String {
    let name = html_escape(&setup.app_name);
    let label = html_escape(&setup.label);
    let help = html_escape(&setup.help);
    let error = rejected.map_or(String::new(), |_| {
        format!("<p class=error>That isn't a {label}. {help}</p>")
    });
    let value = rejected.or(setup.stored.as_deref()).unwrap_or_default();
    let field = if setup.choices.is_empty() {
        let value = html_escape(value);
        format!(
            r#"<input name=tenant value="{value}" autocomplete=off autocapitalize=off spellcheck=false required autofocus>"#
        )
    } else {
        let options: String = setup
            .choices
            .iter()
            .map(|(choice, choice_label)| {
                let selected = if choice == value { " selected" } else { "" };
                format!(
                    r#"<option value="{}"{selected}>{}</option>"#,
                    html_escape(choice),
                    html_escape(choice_label)
                )
            })
            .collect();
        format!(
            r#"<select name=tenant required autofocus><option value="">Choose one</option>{options}</select>"#
        )
    };
    let byo = if setup.byo {
        format!(
            "<p>Admins: <button name=setup value=1>Set up or replace this account's {name} connection</button></p>"
        )
    } else {
        String::new()
    };
    let title = format!("Connect {}", setup.app_name);
    let body = format!(
        r#"<h1>Connect {name}</h1>
<p>{help}</p>
{error}
<form method=post>
<label>{label}{field}</label>
<button>Continue to {name}</button>
{byo}
</form>"#
    );
    site::bare(&title, &body)
}

/// The setup page. Everything interpolated is ours or validated: the manifest
/// URL is percent-encoded and a stored client ID is digits and a dot.
fn customer_app_page(setup: &CustomerAppSetup, error: Option<&str>) -> String {
    let manifest_url = setup.manifest_url.replace('&', "&amp;");
    let error = error.map_or(String::new(), |text| format!("<p class=error>{text}</p>"));
    let (stored, secret_required) = match &setup.stored_client_id {
        Some(id) => (
            format!(
                "<p>Using your app <code>{id}</code>. <button name=use_stored>Continue with it</button></p><p>Or replace it:</p>"
            ),
            "",
        ),
        None => (String::new(), "required"),
    };
    let title = "Connect Slack";
    let body = format!(
        r#"<h1>Connect Slack</h1>
<p>Slack only opens its AI tools to apps that belong to your workspace, so your workspace needs its own small app. It takes a few minutes, and you only do it once. It stays yours: you can delete it in Slack at any time.</p>
<p>Keep this window open. It works for 10 minutes. If Slack says you can't create apps, a workspace admin has to allow it first.</p>
{error}
<form method=post>
{stored}
<ol>
<li><a href="{manifest_url}" target=_blank rel=noopener>Open Slack's new app page</a> and sign in if it asks. Slack warns that the manifest was created by a 3rd party: that's us, and it's expected. Pick your workspace, click Next, then Create and Install.</li>
<li>A new tab asks you to allow the app. Click Allow. That tab closes itself.</li>
<li>Back on Your Apps, reload the page and open the new Macro Connect app. Under App Credentials, copy the Client ID, click Show next to Client Secret and copy that too. Paste both below.</li>
<li>Click Continue to Slack, then Allow once more. This second one connects your account.</li>
</ol>
<label>Client ID<input name=client_id autocomplete=off {secret_required}></label>
<label>Client Secret<input name=client_secret type=password autocomplete=off {secret_required}></label>
<button>Continue to Slack</button>
</form>"#
    );
    site::bare(title, &body)
}

#[utoipa::path(get, path = "/v1/oauth/client-metadata.json", responses((status = 200, description = "OAuth client metadata document")))]
async fn client_metadata(
    State(state): State<AppState>,
    headers: axum::http::HeaderMap,
) -> Json<serde_json::Value> {
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok());
    let client_id = state.oauth.client_metadata_url_for_host(host);
    Json(client_metadata_document(&client_id, &client_id))
}

/// A customer's own CIMD client, at an app with a client per customer (a new
/// consent there may end the vendor user's older grants to the same client):
/// the same document, named by its own URL. Stateless; any well-formed
/// partition answers.
#[utoipa::path(get, path = "/v1/oauth/clients/{partition}/client-metadata.json", params(("partition" = String, Path, description = "32 lowercase hex digits")), responses((status = 200, description = "OAuth client metadata document"), (status = 404)))]
async fn partition_client_metadata(
    State(state): State<AppState>,
    Path(partition): Path<String>,
    headers: axum::http::HeaderMap,
) -> Response {
    if !is_client_partition(&partition) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok());
    let client_id = state
        .oauth
        .partition_metadata_url_for_host(host, &partition);
    let shared = state.oauth.client_metadata_url_for_host(host);
    Json(client_metadata_document(&client_id, &shared)).into_response()
}

/// The CIMD document for `client_id`, whose callback is the one beside
/// `shared`, the deployment's own document for the same host.
fn client_metadata_document(client_id: &str, shared: &str) -> serde_json::Value {
    serde_json::json!({
        "client_id": client_id,
        "client_name": "Macro Connect",
        "redirect_uris": [shared.replace("/client-metadata.json", "/callback")],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none"
    })
}

/// What a callback answers, decided from its query alone.
#[derive(Debug, PartialEq, Eq)]
enum CallbackPage<'a> {
    /// A connect session's callback: the flow decides, by this state.
    Flow(&'a str),
    /// An install started on the vendor's side (a marketplace listing): a
    /// code and no state. No customer or user to bind it to, so the code is
    /// never exchanged, stored, logged, or shown.
    Installed,
    /// No state and nothing installed: some vendors drop `state` when the
    /// user declines, and there is no customer to send them back to.
    Expired,
}

fn callback_page(query: &CallbackQuery) -> CallbackPage<'_> {
    match (&query.state, &query.code, &query.error) {
        (Some(state), _, _) => CallbackPage::Flow(state),
        (None, Some(code), None) if !code.is_empty() => CallbackPage::Installed,
        (None, _, _) => CallbackPage::Expired,
    }
}

#[utoipa::path(get, path = "/v1/oauth/callback", responses((status = 200, description = "Installed page, for an install started from the vendor's marketplace"), (status = 303, description = "Return to customer"), (status = 400)))]
async fn oauth_callback(
    State(state): State<AppState>,
    Query(query): Query<CallbackQuery>,
) -> Response {
    let oauth_state = match callback_page(&query) {
        CallbackPage::Flow(oauth_state) => oauth_state,
        CallbackPage::Installed => return Html(installed_page_html()).into_response(),
        CallbackPage::Expired => return expired_connect_page(),
    };
    let result = state
        .oauth
        .callback(
            oauth_state,
            query.code.as_deref(),
            query.error.as_deref(),
            query.iss.as_deref(),
        )
        .await;
    match result {
        Ok((url, _)) => Redirect::to(&url).into_response(),
        Err(Error::InvalidState) => expired_connect_page(),
        Err(error) => {
            tracing::warn!(error = ?error, "OAuth callback failed before the customer's redirect");
            let (status, _) = api_error(error);
            (status, Html(connect_failed_page())).into_response()
        }
    }
}

async fn customer_auth(
    State(state): State<AppState>,
    mut request: Request,
    next: Next,
) -> Response {
    let Some(key) = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    match state.service.authenticate(key).await {
        Ok(key) if key.suspended => (
            StatusCode::FORBIDDEN,
            Json(ErrorResponse {
                error: "customer_suspended".to_owned(),
            }),
        )
            .into_response(),
        Ok(key) => {
            request.extensions_mut().insert(key.customer_id);
            request.extensions_mut().insert(ApiKeyId(key.key_id));
            request
                .extensions_mut()
                .insert(EmailUnverified(key.email_unverified));
            next.run(request).await
        }
        Err(Error::InvalidKey) => StatusCode::UNAUTHORIZED.into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

/// Whether the authenticated customer still has to prove its email.
#[derive(Clone, Copy, Debug)]
struct EmailUnverified(bool);

/// Refuses a self-serve customer that hasn't proven its billing email.
/// Runs inside `customer_auth`.
async fn require_verified_email(request: Request, next: Next) -> Response {
    match request.extensions().get::<EmailUnverified>() {
        Some(EmailUnverified(false)) => next.run(request).await,
        _ => (
            StatusCode::FORBIDDEN,
            Json(ErrorResponse {
                error: "email_unverified".to_owned(),
            }),
        )
            .into_response(),
    }
}

fn api_error(error: Error) -> (StatusCode, Json<ErrorResponse>) {
    let (status, code) = match error {
        Error::NotFound => (StatusCode::NOT_FOUND, "not_found"),
        Error::NeedsReauth => (StatusCode::CONFLICT, "needs_reauth"),
        Error::InvalidKey => (StatusCode::UNAUTHORIZED, "invalid_key"),
        Error::InvalidRequest(reason) => (StatusCode::BAD_REQUEST, reason),
        Error::InvalidState => (StatusCode::BAD_REQUEST, "invalid_state"),
        Error::Conflict(reason) => (StatusCode::CONFLICT, reason),
        Error::OAuth => (StatusCode::BAD_GATEWAY, "oauth_failed"),
        Error::Storage(_) | Error::Cipher => (StatusCode::INTERNAL_SERVER_ERROR, "internal_error"),
    };
    (
        status,
        Json(ErrorResponse {
            error: code.to_owned(),
        }),
    )
}

/// A listed connection's `access`, as the wire spells it. An app gone from
/// the catalog serves nothing.
fn connection_access(
    apps: &[App],
    app_id: &str,
    scopes: &[String],
    leg: &domain::ApiLeg,
) -> Vec<String> {
    apps.iter()
        .find(|app| app.id.as_str() == app_id)
        .map(|app| {
            domain::oauth::connection_access(app, scopes, leg)
                .into_iter()
                .map(|access| match access {
                    Access::Mcp => "mcp".to_owned(),
                    Access::Api => "api".to_owned(),
                })
                .collect()
        })
        .unwrap_or_default()
}

#[utoipa::path(get, path = "/v1/users/{external_user_id}/connections", params(("external_user_id" = String, Path)), responses((status = 200, body = [Connection]), (status = 401)), security(("customer_key" = [])))]
async fn list_connections(
    State(state): State<AppState>,
    axum::extract::Extension(customer_id): axum::extract::Extension<uuid::Uuid>,
    Path(user_id): Path<String>,
) -> Result<Json<Vec<Connection>>, (StatusCode, Json<ErrorResponse>)> {
    state
        .service
        .list(customer_id, &user_id)
        .await
        .map(|connections| {
            Json(
                connections
                    .into_iter()
                    .map(|connection| Connection {
                        access: connection_access(
                            state.apps,
                            &connection.app_id,
                            &connection.scopes,
                            &connection.api_leg,
                        ),
                        status: match connection.status {
                            DomainConnectionStatus::Active => ConnectionStatus::Active,
                            DomainConnectionStatus::NeedsReauth => ConnectionStatus::NeedsReauth,
                        },
                        scopes: connection.scopes,
                        created_at: connection.created_at,
                        app_id: connection.app_id,
                        reauth_reason: connection.reauth_reason,
                    })
                    .collect(),
            )
        })
        .map_err(api_error)
}

#[derive(Deserialize)]
struct CustomerConnectionsQuery {
    limit: Option<u16>,
    cursor: Option<String>,
    app_id: Option<String>,
    status: Option<String>,
}

#[utoipa::path(get, path = "/v1/connections", params(("limit" = Option<u16>, Query, description = "Page size, default 100, maximum 500"), ("cursor" = Option<String>, Query, description = "Opaque next_cursor from the prior page"), ("app_id" = Option<String>, Query), ("status" = Option<String>, Query, description = "active or needs_reauth")), responses((status = 200, body = ConnectionsPage), (status = 400, body = ErrorResponse, description = "invalid_limit, invalid_cursor, invalid_app_id, or invalid_status"), (status = 401)), security(("customer_key" = [])))]
async fn list_customer_connections(
    State(state): State<AppState>,
    axum::extract::Extension(customer_id): axum::extract::Extension<uuid::Uuid>,
    Query(query): Query<CustomerConnectionsQuery>,
) -> Result<Json<ConnectionsPage>, (StatusCode, Json<ErrorResponse>)> {
    let page = state
        .service
        .list_customer_connections(
            customer_id,
            domain::ConnectionsFilter {
                limit: query.limit,
                cursor: query.cursor,
                app_id: query.app_id,
                status: query.status,
            },
        )
        .await
        .map_err(api_error)?;
    Ok(Json(ConnectionsPage {
        items: page
            .items
            .into_iter()
            .map(|item| ListedConnection {
                access: connection_access(state.apps, &item.app_id, &item.scopes, &item.api_leg),
                external_user_id: item.external_user_id,
                app_id: item.app_id,
                status: match item.status {
                    DomainConnectionStatus::Active => ConnectionStatus::Active,
                    DomainConnectionStatus::NeedsReauth => ConnectionStatus::NeedsReauth,
                },
                scopes: item.scopes,
                created_at: item.created_at,
                updated_at: item.updated_at,
                access_token_expires_at: item.access_token_expires_at,
                reauth_reason: item.reauth_reason,
            })
            .collect(),
        next_cursor: page.next_cursor,
    }))
}

#[utoipa::path(get, path = "/v1/users", params(("limit" = Option<u16>, Query, description = "Users per page, default 100, maximum 500"), ("cursor" = Option<String>, Query, description = "Opaque next_cursor from the prior page"), ("app_id" = Option<String>, Query), ("status" = Option<String>, Query, description = "active or needs_reauth")), responses((status = 200, body = UsersPage), (status = 400, body = ErrorResponse, description = "invalid_limit, invalid_cursor, invalid_app_id, or invalid_status"), (status = 401)), security(("customer_key" = [])))]
async fn list_users(
    State(state): State<AppState>,
    axum::extract::Extension(customer_id): axum::extract::Extension<uuid::Uuid>,
    Query(query): Query<CustomerConnectionsQuery>,
) -> Result<Json<UsersPage>, (StatusCode, Json<ErrorResponse>)> {
    let page = state
        .service
        .list_users(
            customer_id,
            domain::ConnectionsFilter {
                limit: query.limit,
                cursor: query.cursor,
                app_id: query.app_id,
                status: query.status,
            },
        )
        .await
        .map_err(api_error)?;
    Ok(Json(UsersPage {
        items: page
            .items
            .into_iter()
            .map(|user| ListedUser {
                external_user_id: user.external_user_id,
                first_connected_at: user.first_connected_at,
                connections: user
                    .connections
                    .into_iter()
                    .map(|item| ListedConnection {
                        access: connection_access(
                            state.apps,
                            &item.app_id,
                            &item.scopes,
                            &item.api_leg,
                        ),
                        external_user_id: item.external_user_id,
                        app_id: item.app_id,
                        status: match item.status {
                            DomainConnectionStatus::Active => ConnectionStatus::Active,
                            DomainConnectionStatus::NeedsReauth => ConnectionStatus::NeedsReauth,
                        },
                        scopes: item.scopes,
                        created_at: item.created_at,
                        updated_at: item.updated_at,
                        access_token_expires_at: item.access_token_expires_at,
                        reauth_reason: item.reauth_reason,
                    })
                    .collect(),
            })
            .collect(),
        next_cursor: page.next_cursor,
    }))
}

#[utoipa::path(get, path = "/v1/connections/summary", responses((status = 200, body = ConnectionsSummary), (status = 401)), security(("customer_key" = [])))]
async fn connections_summary(
    State(state): State<AppState>,
    axum::extract::Extension(customer_id): axum::extract::Extension<uuid::Uuid>,
) -> Result<Json<ConnectionsSummary>, (StatusCode, Json<ErrorResponse>)> {
    let summary = state
        .service
        .connections_summary(customer_id)
        .await
        .map_err(api_error)?;
    Ok(Json(ConnectionsSummary {
        users: summary.users,
        connections: summary.connections,
        needs_reauth: summary.needs_reauth,
        apps: summary
            .apps
            .into_iter()
            .map(|app| AppConnectionsSummary {
                app_id: app.app_id,
                active: app.active,
                needs_reauth: app.needs_reauth,
            })
            .collect(),
    }))
}

#[utoipa::path(delete, path = "/v1/users/{external_user_id}/connections/{app_id}", params(("external_user_id" = String, Path), ("app_id" = String, Path)), responses((status = 200, body = DeleteResponse, description = "Deleted; says whether the vendor revoked the grant too"), (status = 401), (status = 404)), security(("customer_key" = [])))]
async fn delete_connection(
    State(state): State<AppState>,
    axum::extract::Extension(customer_id): axum::extract::Extension<uuid::Uuid>,
    Path((user_id, app_id)): Path<(String, String)>,
) -> Result<Json<DeleteResponse>, (StatusCode, Json<ErrorResponse>)> {
    match state
        .oauth
        .disconnect(customer_id, &user_id, &app_id)
        .await
        .map_err(api_error)?
    {
        Some(disconnected) => Ok(Json(DeleteResponse {
            vendor_grant_revoked: disconnected.vendor_grant_revoked,
        })),
        None => Err(api_error(Error::NotFound)),
    }
}

#[utoipa::path(get, path = "/v1/users/{external_user_id}/connections/{app_id}/token", params(("external_user_id" = String, Path), ("app_id" = String, Path)), responses((status = 200, body = TokenResponse), (status = 401), (status = 404), (status = 409, body = ErrorResponse, description = "Token expired; reauthorization required")), security(("customer_key" = [])))]
async fn export_token(
    State(state): State<AppState>,
    axum::extract::Extension(customer_id): axum::extract::Extension<uuid::Uuid>,
    Path((user_id, app_id)): Path<(String, String)>,
) -> Result<Json<TokenResponse>, (StatusCode, Json<ErrorResponse>)> {
    let mut grant = state
        .oauth
        .export(customer_id, &user_id, &app_id)
        .await
        .map_err(api_error)?;
    Ok(Json(TokenResponse {
        access_token: std::mem::take(&mut grant.access_token),
        expires_at: grant.expires_at,
    }))
}

fn router(state: AppState) -> Router {
    let admin = state.admin.clone();
    // What reaches users' tools: a self-serve customer proves its email first.
    let gated = Router::new()
        .route(
            accounts::CONNECT_SESSIONS_ROUTE,
            post(create_connect_session),
        )
        .route(accounts::TOKEN_ROUTE, get(export_token))
        .route(
            accounts::MCP_ROUTE,
            post(mcp::proxy).get(mcp::proxy).delete(mcp::proxy),
        )
        .route_layer(middleware::from_fn(require_verified_email));
    let protected = Router::new()
        .route("/v1/connections", get(list_customer_connections))
        .route("/v1/users", get(list_users))
        .route("/v1/connections/summary", get(connections_summary))
        .route(
            "/v1/users/{external_user_id}/connections",
            get(list_connections),
        )
        .route(
            "/v1/users/{external_user_id}/connections/{app_id}",
            axum::routing::delete(delete_connection),
        )
        .route(
            "/v1/account",
            get(accounts::get_account).patch(accounts::update_account),
        )
        .route(
            "/v1/account/keys",
            get(accounts::list_keys).post(accounts::create_key),
        )
        .route(
            "/v1/account/keys/{key_id}",
            axum::routing::delete(accounts::revoke_key),
        )
        .route("/v1/account/usage", get(accounts::get_usage))
        .route(
            "/v1/account/email/verification",
            post(email_verification::resend),
        )
        .merge(customer_clients::routes())
        .merge(gated)
        // The last layer runs first: a request is authenticated, then metered.
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            accounts::meter,
        ))
        .route_layer(middleware::from_fn_with_state(state.clone(), customer_auth));
    let operator = Router::new()
        .route(
            "/v1/operator/customers",
            get(accounts::operator_list_customers).post(accounts::operator_create_customer),
        )
        .route(
            "/v1/operator/customers/{id}",
            get(accounts::operator_get_customer).patch(accounts::operator_update_customer),
        )
        .route(
            "/v1/operator/customers/{id}/keys",
            post(accounts::operator_create_key),
        )
        .route(
            "/v1/operator/customers/{id}/keys/{key_id}",
            axum::routing::delete(accounts::operator_revoke_key),
        )
        .route(
            "/v1/operator/customers/{id}/usage",
            get(accounts::operator_get_usage),
        )
        .route(funnel::ROUTE, get(funnel::operator_funnel))
        .route_layer(middleware::from_fn_with_state(
            state.clone(),
            accounts::operator_auth,
        ));
    let routes = Router::new()
        .route("/", get(home_page))
        .route("/llms.txt", get(llms_txt))
        .route("/connected", get(connected_page))
        .route(
            "/privacy",
            get(|State(state): State<AppState>| async move {
                prose_page(
                    &state,
                    "Privacy policy",
                    include_str!("../pages/privacy.html"),
                )
            }),
        )
        .route(
            "/terms",
            get(|State(state): State<AppState>| async move {
                prose_page(
                    &state,
                    "Terms of service",
                    include_str!("../pages/terms.html"),
                )
            }),
        )
        .route(
            "/slack",
            get(|State(state): State<AppState>| async move {
                prose_page(
                    &state,
                    "Macro Connect for Slack",
                    include_str!("../pages/slack.html"),
                )
            }),
        )
        .route(
            "/support",
            get(|State(state): State<AppState>| async move {
                prose_page(&state, "Support", include_str!("../pages/support.html"))
            }),
        )
        .route(
            "/slack/consent.png",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/png")],
                    include_bytes!("../pages/slack/consent.png").as_slice(),
                )
            }),
        )
        .route(
            "/slack/connected.png",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/png")],
                    include_bytes!("../pages/slack/connected.png").as_slice(),
                )
            }),
        )
        .route(
            "/slack/home.png",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/png")],
                    include_bytes!("../pages/slack/home.png").as_slice(),
                )
            }),
        )
        .route("/catalog", get(catalog_html))
        .route("/health", get(health))
        .route("/v1/catalog", get(catalog))
        .route("/v1/catalog/{id}", get(catalog_app))
        .route("/v1/catalog/{id}/icon.svg", get(icon))
        .route(
            "/v1/connect/{token}",
            get(authorize_connect).post(save_connect_form),
        )
        .route("/v1/oauth/client-metadata.json", get(client_metadata))
        .route(
            "/v1/oauth/clients/{partition}/client-metadata.json",
            get(partition_client_metadata),
        )
        .route("/v1/oauth/callback", get(oauth_callback))
        // A customer's own DCR callback; the state says everything else.
        .route("/v1/oauth/callback/{partition}", get(oauth_callback))
        .route("/openapi.json", get(openapi))
        .merge(site::routes())
        .merge(signup::routes())
        .merge(email_verification::routes())
        .merge(slack_home::routes())
        .merge(protected)
        .merge(operator)
        .with_state(state);
    let routes = match admin {
        Some(admin) => routes.merge(admin::router(admin)),
        None => routes,
    };
    routes
        .layer(middleware::from_fn(security::layer))
        .layer(http_trace_layer())
}

#[tokio::main]
async fn main() -> Result<(), rootcause::Report> {
    let cli = Cli::parse();
    match cli.command {
        Some(Command::MintOperatorKey) => {
            mint_operator_key();
            return Ok(());
        }
        Some(Command::MintTotpSecret) => {
            println!("{}", connect_platform::Totp::generate_base32().as_str());
            return Ok(());
        }
        Some(Command::TotpCode) => return totp_code(),
        _ => {}
    }
    let apps = all_apps().map_err(rootcause::Report::new)?;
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
    let telemetry = Telemetry::init("connect_api", &source)?;
    if let Some(path) = source.optional("CONNECT_VENDOR_MOCKS") {
        tracing::info!(
            "vendor mocks: {} apps served from {}",
            config.apps.len(),
            path
        );
    }
    drop(source);
    let result = match cli.command {
        Some(Command::CreateCustomer {
            name,
            redirect_origin,
        }) => create_customer(&config, &name, &redirect_origin).await,
        Some(Command::SetRedirectOrigins {
            customer_id,
            origins,
        }) => set_redirect_origins(&config, customer_id, &origins).await,
        Some(Command::MintOperatorKey | Command::MintTotpSecret | Command::TotpCode) | None => {
            run(&config, config.apps).await
        }
    };
    telemetry.shutdown()?;
    result
}

/// Connections per task. Infra runs at most `maxTasks` tasks (infra/stacks/macro-connect/index.ts)
/// on a database that allows about 190, so this times that stays under it
/// with room for migrations and an operator's psql.
const POOL_SIZE: u32 = 32;
/// A request waiting longer than this for a connection fails rather than
/// stacking up behind a stuck one until the load balancer gives up.
const POOL_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(10);

async fn run(config: &Config, apps: &'static [App]) -> Result<(), rootcause::Report> {
    let pool = PgPoolOptions::new()
        .max_connections(POOL_SIZE)
        .acquire_timeout(POOL_ACQUIRE_TIMEOUT)
        .connect(&config.database_url)
        .await?;
    MIGRATOR.run(&pool).await?;
    let seeds = PostgresRepository::new(pool.clone());
    for customer in &config.customers {
        seeds
            .seed_customer(&customer.name, &customer.key, &customer.origins)
            .await
            .map_err(rootcause::Report::new)?;
    }
    let wrapper: Arc<dyn outbound::KeyWrapper> = if let Some(key_id) = &config.kms_key_id {
        let aws = load_aws_config().await;
        Arc::new(KmsKeyWrapper::new(
            aws_sdk_kms::Client::new(&aws),
            key_id.clone(),
        ))
    } else if let Some(key) = &config.local_wrapping_key {
        Arc::new(LocalKeyWrapper::from_base64(key).map_err(rootcause::Report::new)?)
    } else {
        return Err(
            rootcause::Report::new(connect_platform::ConfigError::Missing(
                "CONNECT_KMS_KEY_ID or CONNECT_LOCAL_WRAPPING_KEY",
            ))
            .into(),
        );
    };
    let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(wrapper));
    let mailer: Option<Arc<dyn admin::Mailer>> = match &config.admin_email_from {
        Some(from) => {
            let client = aws_sdk_sesv2::Client::new(&load_aws_config().await);
            Some(Arc::new(SesMailer::new(client, from.clone())))
        }
        None => None,
    };
    // `/admin` needs both its factors: the emailed code and the TOTP code.
    let admin = mailer
        .clone()
        .zip(config.admin_totp.clone())
        .map(|(mailer, totp)| Arc::new(admin::Admin::new(pool.clone(), apps, mailer, totp)));
    let mcp_http = VendorMcp::new().map_err(rootcause::Report::new)?;
    let (google_drive, google_apis, slack, autodesk, highlevel) = match &config.vendor_mocks {
        Some(mocks) => mocks.api_clients().map_err(rootcause::Report::new)?,
        None => (
            GoogleDriveApi::new().map_err(rootcause::Report::new)?,
            GoogleApis::new().map_err(rootcause::Report::new)?,
            SlackApi::new().map_err(rootcause::Report::new)?,
            AutodeskApi::new().map_err(rootcause::Report::new)?,
            HighLevelApi::new().map_err(rootcause::Report::new)?,
        ),
    };
    // The OAuth service tells the Homes when Slack connects or disconnects,
    // and the Homes ask it for the bot: it's theirs weakly, once it exists.
    let bots = Arc::new(slack_home::OAuthBots::default());
    let slack_homes = slack_home::SlackHomes::new(
        pool.clone(),
        slack.clone(),
        bots.clone(),
        &config.public_url,
    );
    let repository = Arc::new(PostgresRepository::new(pool));
    let mut service = Service::new(repository.clone())
        .with_operator_key_hashes(config.operator_key_hashes.clone());
    if let Some(totp) = &config.admin_totp {
        service = service.with_operator_totp(totp.clone());
    }
    let service = Arc::new(service);
    let oauth = Arc::new(
        OAuthService::new(
            repository,
            cipher,
            Arc::new(VendorOAuth::new().map_err(rootcause::Report::new)?),
            apps,
            config.public_url.clone(),
            config.own_apps.clone(),
        )
        .with_retired_own_apps(config.retired_own_apps.clone())
        .with_legacy_host(config.legacy_host.clone())
        .with_whole_grants_shared_with(config.whole_grants_shared_with.clone())
        .with_slack_home(Arc::new(slack_homes.clone())),
    );
    bots.set(&oauth);
    tokio::spawn(keep_grants_alive(oauth.clone()));
    let listener = TcpListener::bind(("0.0.0.0", config.port)).await?;
    tracing::info!(port = config.port, "connect_api listening");
    axum::serve(
        listener,
        router(AppState {
            apps,
            service,
            oauth,
            mcp_http,
            google_drive,
            google_apis,
            slack,
            autodesk,
            highlevel,
            admin,
            mailer,
            signup_daily_limit: config.signup_daily_limit,
        })
        // The API connectors record tool calls through it, and the disconnect
        // pages read its links (see `slack_home`).
        .layer(axum::Extension(slack_homes)),
    )
    .with_graceful_shutdown(shutdown_signal())
    .await?;
    Ok(())
}

/// How often each task looks for grants due a refresh: idle ones whose
/// refresh token is running out, and ones whose last refresh the vendor
/// failed, which must be tried again inside the vendor's reuse interval
/// (Atlassian's is ten minutes). Tasks sweep side by side; a grant's lock has
/// one refresh it.
const KEEP_ALIVE_INTERVAL: Duration = Duration::from_secs(60);

/// Refreshes grants nobody is using before their refresh token ends, for as
/// long as the process runs (see `OAuthService::refresh_idle_grants`).
async fn keep_grants_alive(oauth: Arc<OAuthService>) {
    let mut ticks = tokio::time::interval(KEEP_ALIVE_INTERVAL);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        match oauth.refresh_idle_grants().await {
            Ok(0) => {}
            Ok(checked) => tracing::info!(checked, "idle grants refreshed"),
            Err(error) => tracing::warn!(error = %error, "idle grant sweep failed"),
        }
    }
}

/// Ctrl-C locally, SIGTERM from ECS: either drains in-flight requests
/// before the task stops, instead of ECS killing it mid-call 30 s later.
async fn shutdown_signal() {
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(error) => {
                tracing::error!(error = %error, "no SIGTERM handler");
                std::future::pending::<()>().await;
            }
        }
    };
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        () = terminate => {}
    }
    tracing::info!("shutting down");
}

/// A new operator key and its hash, as `mint-operator-key` prints them.
fn new_operator_key() -> (zeroize::Zeroizing<String>, String) {
    use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
    use rand::RngCore as _;
    let mut bytes = zeroize::Zeroizing::new([0_u8; 32]);
    rand::rng().fill_bytes(&mut *bytes);
    let key = zeroize::Zeroizing::new(format!("cop_{}", URL_SAFE_NO_PAD.encode(*bytes)));
    let hash = hex(&Sha256::digest(key.as_bytes()));
    (key, hash)
}

/// The key goes to whoever runs the operator API and is stored nowhere here;
/// the hash goes into `CONNECT_OPERATOR_KEY_HASHES`.
fn totp_code() -> Result<(), rootcause::Report> {
    let mut secret = zeroize::Zeroizing::new(String::new());
    std::io::stdin().read_line(&mut secret)?;
    let totp =
        connect_platform::Totp::from_base32(secret.trim()).map_err(rootcause::Report::new)?;
    println!("{}", totp.code_at(connect_platform::now_secs()));
    Ok(())
}

fn mint_operator_key() {
    let (key, hash) = new_operator_key();
    println!("{}", key.as_str());
    println!("{hash}");
}

async fn create_customer(
    config: &Config,
    name: &str,
    origins: &[String],
) -> Result<(), rootcause::Report> {
    for origin in origins {
        validate_origin(origin).map_err(rootcause::Report::new)?;
    }
    let pool = PgPoolOptions::new().connect(&config.database_url).await?;
    MIGRATOR.run(&pool).await?;
    let key = PostgresRepository::new(pool)
        .create_customer_with_origins(name, origins)
        .await
        .map_err(rootcause::Report::new)?;
    println!("{}", key.as_str());
    Ok(())
}

async fn set_redirect_origins(
    config: &Config,
    customer_id: uuid::Uuid,
    origins: &[String],
) -> Result<(), rootcause::Report> {
    for origin in origins {
        validate_origin(origin).map_err(rootcause::Report::new)?;
    }
    let pool = PgPoolOptions::new().connect(&config.database_url).await?;
    MIGRATOR.run(&pool).await?;
    let updated = update_redirect_origins(&PostgresRepository::new(pool), customer_id, origins)
        .await
        .map_err(rootcause::Report::new)?;
    if !updated {
        return Err(rootcause::Report::new(Error::NotFound).into());
    }
    Ok(())
}

#[cfg(test)]
mod funnel_test;
#[cfg(test)]
mod fuzz_test;
#[cfg(test)]
mod load_test;
#[cfg(test)]
mod oauth_test;
#[cfg(test)]
mod test;
#[cfg(test)]
mod vendor_mock_test;
