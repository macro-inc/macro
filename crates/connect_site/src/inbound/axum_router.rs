//! The public site's routes: its pages and the assets every page loads.

use std::sync::Arc;

use axum::{
    Router,
    extract::State,
    http::header,
    response::{Html, IntoResponse},
    routing::get,
};
use connect_client::wire::{CatalogEntry, CatalogStatus};

use crate::render::{self, COPY_JS, CSS, FONTS};

/// A static asset, cached for a year: its URL carries its version.
fn asset(content_type: &'static str, body: impl IntoResponse + 'static) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        body,
    )
}

/// What the site's pages need: whether signup is open, the public URL, and
/// the catalog, which is fixed for the life of the process.
#[derive(Clone)]
pub struct SiteState {
    /// Whether this deployment takes signups.
    pub signup_open: bool,
    /// The deployment's public URL, without a trailing slash.
    pub public_base: String,
    /// The catalog's apps, superseded ones left out, as `/v1/catalog` lists them.
    pub catalog: Arc<[CatalogEntry]>,
}

/// The apps people can connect on this deployment.
fn live_apps(state: &SiteState) -> usize {
    state
        .catalog
        .iter()
        .filter(|entry| entry.status == CatalogStatus::Live)
        .count()
}

async fn home_page(State(state): State<SiteState>) -> Html<String> {
    Html(render::home(
        state.signup_open,
        &state.public_base,
        live_apps(&state),
    ))
}

async fn llms_txt(
    State(state): State<SiteState>,
) -> ([(header::HeaderName, &'static str); 1], String) {
    (
        [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        render::llms(state.signup_open, &state.public_base),
    )
}

fn prose_page(state: &SiteState, title: &str, body: &str) -> Html<String> {
    Html(render::prose(
        &format!("{title} | Macro Connect"),
        body,
        state.signup_open,
    ))
}

async fn catalog_html(State(state): State<SiteState>) -> Html<String> {
    Html(crate::render::catalog::render(
        &state.catalog,
        state.signup_open,
    ))
}

/// The site's stylesheet, scripts and fonts. Pages load them from here,
/// because the content security policy runs no inline style or script and
/// loads no font from elsewhere.
fn assets() -> Router<SiteState> {
    let fonts = FONTS.iter().fold(Router::new(), |router, &(path, bytes)| {
        router.route(path, get(move || async move { asset("font/woff2", bytes) }))
    });
    fonts
        .route(
            "/assets/site.css",
            get(|| async { asset("text/css; charset=utf-8", CSS) }),
        )
        .route(
            "/assets/copy.js",
            get(|| async { asset("text/javascript; charset=utf-8", COPY_JS) }),
        )
}

/// The public site: the homepage, `/llms.txt`, the policies, the catalog
/// page, and the assets every page loads.
pub fn site_router<S: Clone + Send + Sync + 'static>(state: SiteState) -> Router<S> {
    Router::new()
        .route("/", get(home_page))
        .route("/llms.txt", get(llms_txt))
        .route(
            "/privacy",
            get(|State(state): State<SiteState>| async move {
                prose_page(
                    &state,
                    "Privacy policy",
                    include_str!("../../pages/privacy.html"),
                )
            }),
        )
        .route(
            "/terms",
            get(|State(state): State<SiteState>| async move {
                prose_page(
                    &state,
                    "Terms of service",
                    include_str!("../../pages/terms.html"),
                )
            }),
        )
        .route(
            "/slack",
            get(|State(state): State<SiteState>| async move {
                prose_page(
                    &state,
                    "Macro Connect for Slack",
                    include_str!("../../pages/slack.html"),
                )
            }),
        )
        .route(
            "/support",
            get(|State(state): State<SiteState>| async move {
                prose_page(&state, "Support", include_str!("../../pages/support.html"))
            }),
        )
        .route(
            "/slack/consent.png",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/png")],
                    include_bytes!("../../pages/slack/consent.png").as_slice(),
                )
            }),
        )
        .route(
            "/slack/connected.png",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/png")],
                    include_bytes!("../../pages/slack/connected.png").as_slice(),
                )
            }),
        )
        .route(
            "/slack/home.png",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/png")],
                    include_bytes!("../../pages/slack/home.png").as_slice(),
                )
            }),
        )
        .route("/catalog", get(catalog_html))
        .merge(assets())
        .with_state(state)
}
