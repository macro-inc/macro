//! The read-only `/admin` page across all customers, over HTTP. Sign-in is
//! `domain::sign_in`'s: this adapter throttles by client IP, answers every
//! sign-in request the same whatever the address, and carries the session in
//! a cookie.

use std::{net::IpAddr, sync::Arc};

use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, State},
    http::{HeaderMap, HeaderValue, StatusCode, Uri, header},
    middleware,
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
};
use chrono::Utc;
use connect_registry::App;
use serde::Deserialize;
use tracing::Instrument as _;

use self::pages::{STYLE, code_page, login_page, page, render_dashboard};

use crate::domain::{
    dashboard::{Dashboard, UsersQuery},
    ports::{AdminStore, Mailer},
    sign_in::{SESSION_LIFETIME_SECS, SignIn, Throttle},
    totp::Totp,
};

mod pages;

/// The session cookie's name.
pub const COOKIE: &str = "connect_admin_session";
const MAX_FORM_BYTES: usize = 4096;

/// What the code form says after a code is requested, for every address.
pub const SENT_MESSAGE: &str = "If that address is allowed, a code is on its way.";
/// What the code form says after a failed attempt, whatever failed.
pub const FAILED_MESSAGE: &str = "That didn't work. Check the code, or start over for a new one.";

/// `/admin`'s state: the store it reads, the catalog it names apps from, and
/// operator sign-in.
pub struct Admin {
    dashboard: Dashboard,
    apps: &'static [App],
    sign_in: SignIn,
}

impl Admin {
    /// `/admin` over `store`, naming apps from `apps`, mailing codes through
    /// `mailer`, with `totp` as the second factor.
    pub fn new(
        store: Arc<dyn AdminStore>,
        apps: &'static [App],
        mailer: Arc<dyn Mailer>,
        totp: Arc<Totp>,
    ) -> Self {
        Self {
            sign_in: SignIn::new(store.clone(), mailer, totp),
            dashboard: Dashboard::new(store),
            apps,
        }
    }

    /// The IP gate on login and verify. It runs before the address is read, so
    /// a 429 says nothing about one.
    async fn throttle_ip(&self, headers: &HeaderMap) -> Result<(), Response> {
        match self.sign_in.throttle(&client_ip_bucket(headers)).await {
            Ok(Throttle::Limited) => Err((
                StatusCode::TOO_MANY_REQUESTS,
                Html(page(
                    "Too many attempts",
                    "<p>Too many attempts. Try again later.</p>",
                )),
            )
                .into_response()),
            Ok(Throttle::Allowed) => Ok(()),
            Err(error) => {
                tracing::error!(%error, "admin IP throttle failed");
                Err(unavailable())
            }
        }
    }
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

    fn users_query(&self) -> UsersQuery {
        UsersQuery {
            app: self.app.clone(),
            status: self.status.clone(),
            user: self.user.clone(),
            page: self.page,
        }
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

/// The signed-in address, or the response for anyone who isn't signed in.
async fn require_session(admin: &Admin, headers: &HeaderMap) -> Result<String, Response> {
    let session = match session_token(headers) {
        Some(token) => admin.sign_in.operator_session(token).await,
        None => Ok(None),
    };
    match session {
        Ok(Some(email)) => Ok(email),
        Ok(None) => Err((StatusCode::UNAUTHORIZED, Html(login_page())).into_response()),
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
    match admin
        .dashboard
        .load(&filters.users_query(), Utc::now())
        .await
    {
        Ok(data) => Html(render_dashboard(&data, admin.apps, &email, &filters)).into_response(),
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
            admin.sign_in.request_code(&form.email).await;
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
    let accepted = admin
        .sign_in
        .verify(&form.email, &form.code, &form.totp)
        .await;
    match accepted {
        Ok(Some(token)) => (
            [(
                header::SET_COOKIE,
                session_cookie(token.as_str(), SESSION_LIFETIME_SECS),
            )],
            Redirect::to("/admin"),
        )
            .into_response(),
        Ok(None) => (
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
        && let Err(error) = admin.sign_in.sign_out(token).await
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
        (
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; img-src 'self'; style-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'",
        ),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    response
}

/// `/admin`, its sign-in and stylesheet.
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

/// The sign-in constants and hashes the whole-app tests check against.
#[cfg(feature = "test-support")]
pub mod test_items {
    pub use super::{COOKIE, FAILED_MESSAGE, SENT_MESSAGE};
    pub use crate::domain::sign_in::{
        CODE_ALPHABET, CODE_LENGTH, IP_LIMIT, MAX_CODE_ATTEMPTS, code_hash, sha256,
    };
}

#[cfg(test)]
mod test;
