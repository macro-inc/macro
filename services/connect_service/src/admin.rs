//! The read-only `/admin` page across all customers. Only Connect's operator
//! account, `OPERATOR_EMAIL`, signs in, with an emailed one-time code. Every sign-in response is the
//! same whatever the address, and nothing but its hash is stored for a code or
//! a session token. Signing in takes a second factor too: the current code
//! from the deployment's authenticator (TOTP, `CONNECT_ADMIN_TOTP_SECRET`),
//! independent of the mailbox. Both are checked on every attempt, and a miss
//! on either spends one of the emailed code's attempts.

use std::{net::IpAddr, sync::Arc};

use async_trait::async_trait;
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    middleware,
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use connect_registry::App;
use email_address::{EmailAddress, Options};
use html_escape::{encode_double_quoted_attribute as attribute, encode_text as text};
use rand::{Rng as _, RngCore as _};
use serde::Deserialize;
use sha2::{Digest as _, Sha256};
use sqlx::PgPool;
use subtle::ConstantTimeEq as _;
use tracing::Instrument as _;

use crate::outbound::admin_store::{AdminStore, NewSession, UserRow};

/// The one address that may open `/admin`: the privacy policy limits
/// production access to Connect's operators. Plus-addresses and every other
/// @macro.com address are refused.
const OPERATOR_EMAIL: &str = "connect@macro.com";
const COOKIE: &str = "connect_admin_session";
/// Crockford base32: no I, L, O, or U.
const CODE_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE_LENGTH: usize = 8;
const CODE_LIFETIME_SECS: f64 = 600.0;
const MAX_CODE_ATTEMPTS: i32 = 5;
const SESSION_LIFETIME_SECS: u32 = 28_800;
const THROTTLE_WINDOW_SECS: f64 = 900.0;
const IP_LIMIT: i64 = 20;
const EMAIL_LIMIT: i64 = 3;
const API_ROW_SUFFIX: &str = ":api";
const USERS_PER_PAGE: usize = 200;
const MAX_FORM_BYTES: usize = 4096;

const SENT_MESSAGE: &str = "If that address is allowed, a code is on its way.";
const FAILED_MESSAGE: &str = "That didn't work. Check the code, or start over for a new one.";

#[derive(Debug, thiserror::Error)]
#[error("delivery failed: {0}")]
pub struct MailError(pub String);

/// Delivers Connect's mail: `/admin` sign-in codes, and the link a
/// self-serve customer proves its billing email with.
#[async_trait]
pub trait Mailer: Send + Sync {
    async fn deliver_code(&self, to: &str, code: &str) -> Result<(), MailError>;
    /// Mails `link`, which proves `to` is the customer's when followed.
    async fn deliver_verification(&self, to: &str, link: &str) -> Result<(), MailError>;
}

pub struct Admin {
    store: AdminStore,
    apps: &'static [App],
    mailer: Arc<dyn Mailer>,
    /// The second factor, independent of the mailbox.
    totp: Arc<connect_platform::Totp>,
}

impl Admin {
    pub fn new(
        pool: PgPool,
        apps: &'static [App],
        mailer: Arc<dyn Mailer>,
        totp: Arc<connect_platform::Totp>,
    ) -> Self {
        Self {
            store: AdminStore::new(pool),
            apps,
            mailer,
            totp,
        }
    }

    /// Everything behind the login response that could reveal the address:
    /// runs in its own task, and only logs an outcome.
    async fn issue_code(&self, input: &str) {
        let Some(email) = allowed_email(input) else {
            return;
        };
        let bucket = format!("email:{email}");
        match self.store.hit_throttle(&bucket, THROTTLE_WINDOW_SECS).await {
            Ok(hits) if hits > EMAIL_LIMIT => {
                tracing::info!("admin code withheld by the address throttle");
                return;
            }
            Ok(_) => {}
            Err(error) => {
                tracing::error!(%error, "admin code throttle failed");
                return;
            }
        }
        let code = new_code();
        let salt = random_bytes::<16>();
        let hash = code_hash(&salt, &code);
        if let Err(error) = self
            .store
            .replace_code(&email, &salt, &hash, CODE_LIFETIME_SECS)
            .await
        {
            tracing::error!(%error, "admin code could not be stored");
            return;
        }
        match self.mailer.deliver_code(&email, &code).await {
            Ok(()) => tracing::info!("admin code delivered"),
            Err(error) => tracing::error!(%error, "admin code delivery failed"),
        }
    }

    /// The IP gate on login and verify. It runs before the address is read, so
    /// a 429 says nothing about one.
    async fn throttle_ip(&self, headers: &HeaderMap) -> Result<(), Response> {
        match self
            .store
            .hit_throttle(&client_ip_bucket(headers), THROTTLE_WINDOW_SECS)
            .await
        {
            Ok(hits) if hits > IP_LIMIT => Err((
                StatusCode::TOO_MANY_REQUESTS,
                Html(page(
                    "Too many attempts",
                    "<p>Too many attempts. Try again later.</p>",
                )),
            )
                .into_response()),
            Ok(_) => Ok(()),
            Err(error) => {
                tracing::error!(%error, "admin IP throttle failed");
                Err(unavailable())
            }
        }
    }

    async fn session_email(&self, headers: &HeaderMap) -> Result<Option<String>, sqlx::Error> {
        match session_token(headers) {
            Some(token) => self.store.session_email(&sha256(token.as_bytes())).await,
            None => Ok(None),
        }
    }
}

/// The address to send to, lowercased, if it may sign in. Spaces around the
/// input are trimmed in one pass and everything else goes to the parser.
fn allowed_email(input: &str) -> Option<String> {
    let input = input.trim_matches(' ');
    let parsed =
        EmailAddress::parse_with_options(input, Options::default().without_display_text()).ok()?;
    // Display text may be off, but the parser still takes `<a@macro.com>`.
    if parsed.email() != input || !is_operator(input) {
        return None;
    }
    Some(OPERATOR_EMAIL.to_owned())
}

fn is_operator(email: &str) -> bool {
    email.eq_ignore_ascii_case(OPERATOR_EMAIL)
}

/// The last X-Forwarded-For entry is the one the ALB appended, so it's the only
/// one a client can't choose.
fn client_ip_bucket(headers: &HeaderMap) -> String {
    headers
        .get_all("x-forwarded-for")
        .iter()
        .next_back()
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.rsplit(',').next())
        .and_then(|entry| entry.trim().parse::<IpAddr>().ok())
        .map_or_else(|| "ip:unknown".to_owned(), |ip| format!("ip:{ip}"))
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0_u8; N];
    rand::rng().fill_bytes(&mut bytes);
    bytes
}

fn new_code() -> String {
    let mut rng = rand::rng();
    (0..CODE_LENGTH)
        .map(|_| char::from(CODE_ALPHABET[rng.random_range(0..CODE_ALPHABET.len())]))
        .collect()
}

fn normalize_code(input: &str) -> String {
    input
        .chars()
        .filter(|character| !matches!(character, ' ' | '-'))
        .map(|character| character.to_ascii_uppercase())
        .collect()
}

fn sha256(bytes: &[u8]) -> Vec<u8> {
    Sha256::digest(bytes).to_vec()
}

fn code_hash(salt: &[u8], code: &str) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(salt);
    hasher.update(code.as_bytes());
    hasher.finalize().to_vec()
}

fn session_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .find_map(|pair| {
            let (name, value) = pair.trim().split_once('=')?;
            (name == COOKIE).then_some(value)
        })
}

fn session_cookie(token: &str, max_age: u32) -> String {
    format!("{COOKIE}={token}; Path=/admin; HttpOnly; Secure; SameSite=Strict; Max-Age={max_age}")
}

const STYLE: &str = "body{font:14px/1.5 system-ui,sans-serif;max-width:72rem;margin:2rem auto;padding:0 1.25rem;color:#111}\
h1{font-size:1.4rem;margin:0 0 .5rem}h2{font-size:1rem;margin:0 0 .5rem}\
header{display:flex;flex-wrap:wrap;justify-content:space-between;align-items:center;gap:.5rem 1rem;color:#555}\
.stats{display:flex;flex-wrap:wrap;gap:.75rem;margin:1.25rem 0 2rem}\
.stat{border:1px solid #e5e5e5;border-radius:8px;padding:.5rem 1rem;min-width:7rem;color:#555}\
.stat b{display:block;font-size:1.5rem;font-weight:600;color:#111}\
.split{display:grid;grid-template-columns:repeat(auto-fit,minmax(20rem,1fr));gap:2rem;align-items:start;margin-bottom:2rem}\
.scroll{overflow-x:auto}\
table{border-collapse:collapse;width:100%}\
td,th{border-bottom:1px solid #eee;padding:.4rem .5rem;text-align:left}\
th{font-size:.8125rem;font-weight:500;color:#555}\
.counts td+td,.counts th+th{text-align:right;font-variant-numeric:tabular-nums}\
.month{margin-bottom:2rem}.month td:nth-child(2),.month th:nth-child(2){text-align:left}\
.icon{display:inline-block;width:20px;height:20px;margin-right:.5rem;border-radius:4px;vertical-align:middle;object-fit:contain}\
span.icon{background:#eee;color:#555;font-size:12px;line-height:20px;text-align:center}\
.app{color:inherit;text-decoration:none;white-space:nowrap}a.app:hover{text-decoration:underline}\
.status{padding:.1rem .5rem;border-radius:999px;font-size:.8125rem;white-space:nowrap;background:#e8f4ea;color:#1d6b2a}\
.status.warn{background:#fdf1dc;color:#8a5a00}\
.filters{display:flex;flex-wrap:wrap;align-items:center;gap:.5rem;margin-bottom:.75rem}\
input,select,button{font:inherit;padding:.25rem .5rem;border:1px solid #ccc;border-radius:6px;background:#fff}\
button{cursor:pointer}";

fn page(title: &str, body: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"en\"><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <title>{title} | Macro Connect</title><link rel=\"stylesheet\" href=\"/admin/style.css?v={version}\">\n{body}\n</html>\n",
        version = crate::site::version(STYLE),
    )
}

fn login_page() -> String {
    page(
        "Admin sign in",
        "<h1>Macro Connect admin</h1>\
         <form method=\"post\" action=\"/admin/login\">\
         <label>Macro email <input name=\"email\" type=\"email\" autocomplete=\"email\" required></label> \
         <button>Email me a code</button></form>",
    )
}

/// The code form. `email` is what was typed, not what was accepted.
fn code_page(email: &str, message: &str) -> String {
    page(
        "Admin sign in",
        &format!(
            "<h1>Macro Connect admin</h1><p>{message}</p>\
             <form method=\"post\" action=\"/admin/verify\">\
             <input type=\"hidden\" name=\"email\" value=\"{email}\">\
             <label>Emailed code <input name=\"code\" autocomplete=\"one-time-code\" required></label> \
             <label>Authenticator code <input name=\"totp\" inputmode=\"numeric\" autocomplete=\"off\" required></label> \
             <button>Sign in</button></form><p><a href=\"/admin\">Start over</a></p>",
            email = attribute(email),
        ),
    )
}

fn unavailable() -> Response {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Html(page(
            "Unavailable",
            "<p>Something went wrong. Try again.</p>",
        )),
    )
        .into_response()
}

#[derive(Default)]
struct Filters {
    app: Option<String>,
    status: Option<String>,
    user: Option<String>,
    page: u32,
}

impl Filters {
    /// Never fails, so that a bad query can't answer before the session check.
    fn parse(query: Option<&str>) -> Self {
        let mut filters = Self::default();
        for (key, value) in url::form_urlencoded::parse(query.unwrap_or_default().as_bytes()) {
            let value = (!value.is_empty()).then(|| value.into_owned());
            match key.as_ref() {
                "app" => filters.app = value,
                "status" => filters.status = value,
                "user" => {
                    filters.user = value
                        .map(|user| user.trim().to_owned())
                        .filter(|user| !user.is_empty());
                }
                "page" => {
                    filters.page = value.and_then(|page| page.parse().ok()).unwrap_or_default();
                }
                _ => {}
            }
        }
        filters
    }

    fn is_empty(&self) -> bool {
        self.app.is_none() && self.status.is_none() && self.user.is_none()
    }

    fn url(&self, app: Option<&str>, page: u32) -> String {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        if let Some(app) = app {
            query.append_pair("app", app);
        }
        if let Some(status) = &self.status {
            query.append_pair("status", status);
        }
        if let Some(user) = &self.user {
            query.append_pair("user", user);
        }
        if page > 0 {
            query.append_pair("page", &page.to_string());
        }
        format!("/admin?{}#connections", query.finish())
    }

    fn next_page_url(&self) -> String {
        self.url(self.app.as_deref(), self.page.saturating_add(1))
    }

    /// Picking a connector keeps the other filters and starts at page one.
    fn app_url(&self, app: &str) -> String {
        self.url(Some(app), 0)
    }
}

/// An app's API grant sits on its own connection row, `<id>:api`.
fn registry_app<'a>(apps: &'a [App], id: &str) -> Option<&'a App> {
    let id = id.strip_suffix(API_ROW_SUFFIX).unwrap_or(id);
    apps.iter().find(|app| app.id.as_str() == id)
}

fn app_name(apps: &[App], id: &str) -> String {
    match registry_app(apps, id) {
        Some(app) if id.ends_with(API_ROW_SUFFIX) => format!("{} API", app.name),
        Some(app) => app.name.clone(),
        None => id.to_owned(),
    }
}

/// The catalog's icon, or the name's first letter for an app without one.
fn app_icon(apps: &[App], id: &str) -> String {
    let app = registry_app(apps, id);
    if let Some((app, icon)) = app.and_then(|app| Some((app, app.icon_svg?))) {
        return format!(
            "<img class=\"icon\" src=\"/v1/catalog/{id}/icon.svg?v={version}\" alt=\"\" width=\"20\" height=\"20\">",
            id = attribute(app.id.as_str()),
            version = crate::icon_version(icon),
        );
    }
    let name = app_name(apps, id);
    let initial: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
    format!(
        "<span class=\"icon\" aria-hidden=\"true\">{}</span>",
        text(&initial)
    )
}

fn status_label(status: &str) -> &str {
    match status {
        "active" => "Active",
        "needs_reauth" => "Needs re-auth",
        "suspended" => "Suspended",
        other => other,
    }
}

fn time(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%d %H:%M UTC").to_string()
}

fn option(value: &str, label: &str, selected: Option<&str>) -> String {
    format!(
        "<option value=\"{value}\"{selected}>{label}</option>",
        value = attribute(value),
        selected = if selected == Some(value) {
            " selected"
        } else {
            ""
        },
        label = text(label),
    )
}

fn user_row(apps: &[App], user: &UserRow) -> String {
    format!(
        "<tr><td>{customer}</td><td>{user_id}</td>\
         <td><span class=\"app\">{icon}{app}</span></td>\
         <td><span class=\"status{warn}\">{status}</span></td>\
         <td>{connected}</td><td>{expiry}</td></tr>\n",
        customer = text(&user.customer),
        user_id = text(&user.external_user_id),
        icon = app_icon(apps, &user.app_id),
        app = text(&app_name(apps, &user.app_id)),
        warn = if user.status == "active" { "" } else { " warn" },
        status = match &user.reauth_reason {
            Some(reason) =>
                text(&format!("{} ({reason})", status_label(&user.status))).into_owned(),
            None => text(status_label(&user.status)).into_owned(),
        },
        connected = time(user.connected_at),
        expiry = user.token_expires_at.map_or_else(|| "-".to_owned(), time),
    )
}

async fn render_dashboard(
    admin: &Admin,
    email: &str,
    filters: &Filters,
) -> Result<String, sqlx::Error> {
    let totals = admin.store.totals().await?;
    let app_counts = admin.store.app_counts().await?;
    let customers = admin.store.customer_counts().await?;
    let months = admin.store.customer_month().await?;
    let offset = i64::from(filters.page) * USERS_PER_PAGE as i64;
    let mut users = admin
        .store
        .users(
            filters.app.as_deref(),
            filters.status.as_deref(),
            filters.user.as_deref(),
            USERS_PER_PAGE as i64 + 1,
            offset,
        )
        .await?;
    let more = users.len() > USERS_PER_PAGE;
    users.truncate(USERS_PER_PAGE);

    let app_rows: String = app_counts
        .iter()
        .map(|app| {
            format!(
                "<tr><td><a class=\"app\" href=\"{url}\">{icon}{name}</a></td><td>{active}</td><td>{needs_reauth}</td></tr>\n",
                url = attribute(&filters.app_url(&app.app_id)),
                icon = app_icon(admin.apps, &app.app_id),
                name = text(&app_name(admin.apps, &app.app_id)),
                active = app.active,
                needs_reauth = app.needs_reauth,
            )
        })
        .collect();
    let customer_rows: String = customers
        .iter()
        .map(|customer| {
            format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                text(&customer.name),
                customer.users,
                customer.connections,
            )
        })
        .collect();
    let month_rows: String = months
        .iter()
        .map(|customer| {
            format!(
                "<tr><td>{name}</td><td><span class=\"status{warn}\">{status}</span></td>\
                 <td>{keys}</td><td>{users}</td><td>{requests}</td></tr>\n",
                name = text(&customer.name),
                warn = if customer.status == "active" {
                    ""
                } else {
                    " warn"
                },
                status = text(status_label(&customer.status)),
                keys = customer.active_keys,
                users = customer.active_users,
                requests = customer.requests,
            )
        })
        .collect();
    let mut app_choices: Vec<(String, &str)> = app_counts
        .iter()
        .map(|app| (app_name(admin.apps, &app.app_id), app.app_id.as_str()))
        .collect();
    app_choices.sort_by_key(|(name, _)| name.to_lowercase());
    let app_options: String = app_choices
        .iter()
        .map(|(name, id)| option(id, name, filters.app.as_deref()))
        .collect();
    let status_options: String = ["active", "needs_reauth"]
        .iter()
        .map(|status| option(status, status_label(status), filters.status.as_deref()))
        .collect();
    let user_rows: String = if users.is_empty() {
        "<tr><td colspan=\"6\">No connections match.</td></tr>\n".to_owned()
    } else {
        users
            .iter()
            .map(|user| user_row(admin.apps, user))
            .collect()
    };
    let more_link = if more {
        format!(
            "<p><a href=\"{}\">More</a></p>",
            attribute(&filters.next_page_url())
        )
    } else {
        String::new()
    };
    let clear_link = if filters.is_empty() {
        ""
    } else {
        "<a href=\"/admin#connections\">Clear</a>"
    };
    Ok(page(
        "Admin",
        &format!(
            "<header><h1>Macro Connect admin</h1>\
             <form method=\"post\" action=\"/admin/logout\">Signed in as {email} \
             <button>Log out</button></form></header>\n\
             <div class=\"stats\"><div class=\"stat\">Customers <b>{customer_total}</b></div>\
             <div class=\"stat\">Users <b>{user_total}</b></div>\
             <div class=\"stat\">Connections <b>{connection_total}</b></div>\
             <div class=\"stat\">Needs re-auth <b>{needs_reauth_total}</b></div></div>\n\
             <div class=\"split\"><section><h2>Connectors</h2><table class=\"counts\">\
             <tr><th>Connector</th><th>Active</th><th>Needs re-auth</th></tr>\n\
             {app_rows}</table></section>\n\
             <section><h2>Customers</h2><table class=\"counts\">\
             <tr><th>Name</th><th>Users</th><th>Connections</th></tr>\n\
             {customer_rows}</table></section></div>\n\
             <h2 id=\"month\">Customers, {month}</h2>\
             <div class=\"scroll\"><table class=\"counts month\">\
             <tr><th>Name</th><th>Status</th><th>Active keys</th>\
             <th>Active users</th><th>Requests</th></tr>\n\
             {month_rows}</table></div>\n\
             <h2 id=\"connections\">Connections</h2>\
             <form class=\"filters\" method=\"get\" action=\"/admin#connections\">\
             <input name=\"user\" type=\"search\" placeholder=\"Username\" aria-label=\"Username\" value=\"{user}\">\
             <select name=\"app\" aria-label=\"Connector\"><option value=\"\">All connectors</option>{app_options}</select>\
             <select name=\"status\" aria-label=\"Status\"><option value=\"\">All statuses</option>{status_options}</select>\
             <button>Filter</button>{clear_link}</form>\n\
             <div class=\"scroll\"><table><tr><th>Customer</th><th>User</th><th>Connector</th><th>Status</th>\
             <th>Connected at</th><th>Token expiry</th></tr>\n\
             {user_rows}</table></div>\n{more_link}",
            email = text(email),
            month = Utc::now().format("%Y-%m"),
            customer_total = totals.customers,
            user_total = totals.users,
            connection_total = totals.connections,
            needs_reauth_total = totals.needs_reauth,
            user = attribute(filters.user.as_deref().unwrap_or_default()),
        ),
    ))
}

/// The signed-in address, or the response for anyone who isn't signed in.
async fn require_session(admin: &Admin, headers: &HeaderMap) -> Result<String, Response> {
    match admin.session_email(headers).await {
        Ok(Some(email)) if is_operator(&email) => Ok(email),
        // A session issued to any other address, before access was narrowed,
        // is worth nothing.
        Ok(_) => Err((StatusCode::UNAUTHORIZED, Html(login_page())).into_response()),
        Err(error) => {
            tracing::error!(%error, "admin session lookup failed");
            Err(unavailable())
        }
    }
}

async fn dashboard(State(admin): State<Arc<Admin>>, headers: HeaderMap, uri: Uri) -> Response {
    let filters = Filters::parse(uri.query());
    let email = match require_session(&admin, &headers).await {
        Ok(email) => email,
        Err(response) => return response,
    };
    match render_dashboard(&admin, &email, &filters).await {
        Ok(body) => Html(body).into_response(),
        Err(error) => {
            tracing::error!(%error, "admin dashboard query failed");
            unavailable()
        }
    }
}

async fn stylesheet() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        ],
        STYLE,
    )
        .into_response()
}

#[derive(Deserialize)]
struct LoginForm {
    #[serde(default)]
    email: String,
}

async fn login(
    State(admin): State<Arc<Admin>>,
    headers: HeaderMap,
    Form(form): Form<LoginForm>,
) -> Response {
    if let Err(response) = admin.throttle_ip(&headers).await {
        return response;
    }
    let body = code_page(&form.email, SENT_MESSAGE);
    tokio::spawn(
        async move {
            admin.issue_code(&form.email).await;
        }
        .in_current_span(),
    );
    Html(body).into_response()
}

#[derive(Deserialize)]
struct VerifyForm {
    #[serde(default)]
    email: String,
    #[serde(default)]
    code: String,
    /// The authenticator's current code: the second factor.
    #[serde(default)]
    totp: String,
}

async fn verify(
    State(admin): State<Arc<Admin>>,
    headers: HeaderMap,
    Form(form): Form<VerifyForm>,
) -> Response {
    if let Err(response) = admin.throttle_ip(&headers).await {
        return response;
    }
    let token = URL_SAFE_NO_PAD.encode(random_bytes::<32>());
    let accepted = match allowed_email(&form.email) {
        Some(email) => {
            let code = normalize_code(&form.code);
            // Counted with the emailed code: a wrong one spends an attempt.
            let totp_ok = admin.totp.verify_now(&form.totp);
            let token_hash = sha256(token.as_bytes());
            admin
                .store
                .consume_code(
                    &email,
                    MAX_CODE_ATTEMPTS,
                    |salt, stored| bool::from(code_hash(salt, &code).ct_eq(stored)) & totp_ok,
                    NewSession {
                        token_hash: &token_hash,
                        lifetime_secs: f64::from(SESSION_LIFETIME_SECS),
                    },
                )
                .await
        }
        None => Ok(false),
    };
    match accepted {
        Ok(true) => (
            [(
                header::SET_COOKIE,
                session_cookie(&token, SESSION_LIFETIME_SECS),
            )],
            Redirect::to("/admin"),
        )
            .into_response(),
        Ok(false) => (
            StatusCode::UNAUTHORIZED,
            Html(code_page(&form.email, FAILED_MESSAGE)),
        )
            .into_response(),
        Err(error) => {
            tracing::error!(%error, "admin code check failed");
            unavailable()
        }
    }
}

async fn logout(State(admin): State<Arc<Admin>>, headers: HeaderMap) -> Response {
    if let Some(token) = session_token(&headers)
        && let Err(error) = admin.store.delete_session(&sha256(token.as_bytes())).await
    {
        tracing::error!(%error, "admin session delete failed");
        return unavailable();
    }
    (
        [(header::SET_COOKIE, session_cookie("", 0))],
        Redirect::to("/admin"),
    )
        .into_response()
}

async fn security_headers(mut response: Response) -> Response {
    let headers = response.headers_mut();
    for (name, value) in [
        (header::CACHE_CONTROL, "no-store"),
        (header::X_FRAME_OPTIONS, "DENY"),
        (header::REFERRER_POLICY, "no-referrer"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'none'; img-src 'self'; style-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
        ));
    response
}

pub fn router(admin: Arc<Admin>) -> Router {
    Router::new()
        .route("/admin", get(dashboard))
        .route("/admin/style.css", get(stylesheet))
        .route("/admin/login", post(login))
        .route("/admin/verify", post(verify))
        .route("/admin/logout", post(logout))
        .layer(DefaultBodyLimit::max(MAX_FORM_BYTES))
        .layer(middleware::map_response(security_headers))
        .with_state(admin)
}

#[cfg(test)]
mod test;
