//! Users' App Homes in Slack: what's true about their Slack connection through
//! Connect, and their agents' recent tool calls, published with the
//! workspace's bot token whenever it changes, with a link to disconnect.
//! Connect publishes Homes itself: Slack sends it no events.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock, PoisonError, Weak},
    time::{Duration, Instant},
};

use axum::{
    Extension, Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::RngCore as _;
use sha2::{Digest as _, Sha256};
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::outbound::slack::{PublishError, SlackApi};
use connect_core::domain::{
    Error,
    ports::{Disconnects, SlackBot, SlackBots, SlackHome},
};
use connect_site::{render, render::html_escape};

pub mod view;

use crate::domain::{LinkedConnection, SlackHomeStore};

/// At most one publish per connection in this window. A change inside it is
/// published when it ends.
const WINDOW: Duration = Duration::from_secs(20);
/// Where a disconnect link points, before its secret.
const ROUTE: &str = "/v1/slack/home";

/// The OAuth service as the Homes' bot source. The service holds the Homes,
/// so this holds it weakly, set once the service exists.
#[derive(Default)]
pub struct OAuthBots(OnceLock<Weak<dyn SlackBots>>);

impl OAuthBots {
    pub fn set(&self, bots: &Arc<dyn SlackBots>) {
        let _ = self.0.set(Arc::downgrade(bots));
    }

    fn bots(&self) -> Option<Arc<dyn SlackBots>> {
        self.0.get().and_then(Weak::upgrade)
    }
}

#[async_trait::async_trait]
impl SlackBots for OAuthBots {
    async fn slack_bot(&self, customer_id: Uuid, user_id: &str) -> Result<Option<SlackBot>, Error> {
        match self.bots() {
            Some(bots) => bots.slack_bot(customer_id, user_id).await,
            None => Ok(None),
        }
    }

    async fn forget_slack_bot(&self, connection_id: Uuid) -> Result<(), Error> {
        match self.bots() {
            Some(bots) => bots.forget_slack_bot(connection_id).await,
            None => Ok(()),
        }
    }
}

/// A connection's place in the debounce: when it last published, and
/// whether a publish is already waiting.
#[derive(Default)]
struct Slot {
    last: Option<Instant>,
    scheduled: bool,
}

/// Publishes users' App Homes. Cheap to clone; every call returns at once and
/// does its work on a spawned task, so a Home never slows or fails a tool
/// call, a connect, or a disconnect.
#[derive(Clone)]
pub struct SlackHomes {
    inner: Arc<Inner>,
}

struct Inner {
    store: Arc<dyn SlackHomeStore>,
    slack: SlackApi,
    bots: Arc<dyn SlackBots>,
    /// The disconnect link's base: the public URL and [`ROUTE`].
    link_base: String,
    window: Duration,
    slots: Mutex<HashMap<(Uuid, String), Slot>>,
}

impl SlackHomes {
    pub fn new(
        store: Arc<dyn SlackHomeStore>,
        slack: SlackApi,
        bots: Arc<dyn SlackBots>,
        public_url: &Url,
    ) -> Self {
        Self::with_window(store, slack, bots, public_url, WINDOW)
    }

    pub fn with_window(
        store: Arc<dyn SlackHomeStore>,
        slack: SlackApi,
        bots: Arc<dyn SlackBots>,
        public_url: &Url,
        window: Duration,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                store,
                slack,
                bots,
                link_base: format!("{}{ROUTE}", public_url.as_str().trim_end_matches('/')),
                window,
                slots: Mutex::new(HashMap::new()),
            }),
        }
    }

    /// Records an agent's tool call through an API connector, then refreshes
    /// the user's Home when the app is Slack. A failed write is logged.
    pub fn record_call(
        &self,
        customer_id: Uuid,
        user_id: &str,
        app_id: &str,
        tool: &str,
        ok: bool,
    ) {
        let homes = self.clone();
        let (user_id, app_id, tool) = (user_id.to_owned(), app_id.to_owned(), tool.to_owned());
        tokio::spawn(async move {
            let recorded = homes
                .inner
                .store
                .record_call(customer_id, &user_id, &app_id, &tool, ok)
                .await;
            match recorded {
                Ok(()) if app_id == "slack" => homes.refresh(customer_id, user_id),
                Ok(()) => {}
                Err(error) => tracing::warn!(
                    error = %error,
                    app_id = %app_id,
                    "couldn't record a tool call"
                ),
            }
        });
    }

    /// Publishes the user's Home now, or at the end of its window if it
    /// published inside the last one. A refresh while one waits joins it:
    /// the waiting publish reads the state when it runs.
    pub fn refresh(&self, customer_id: Uuid, user_id: String) {
        let inner = &self.inner;
        let key = (customer_id, user_id);
        let delay = {
            let mut slots = inner.slots.lock().unwrap_or_else(PoisonError::into_inner);
            if slots.len() > 4096 {
                slots.retain(|_, slot| {
                    slot.scheduled || slot.last.is_some_and(|last| last.elapsed() < inner.window)
                });
            }
            let slot = slots.entry(key.clone()).or_default();
            if slot.scheduled {
                return;
            }
            slot.scheduled = true;
            slot.last.map_or(Duration::ZERO, |last| {
                inner.window.saturating_sub(last.elapsed())
            })
        };
        let inner = inner.clone();
        tokio::spawn(async move {
            tokio::time::sleep(delay).await;
            {
                let mut slots = inner.slots.lock().unwrap_or_else(PoisonError::into_inner);
                let slot = slots.entry(key.clone()).or_default();
                slot.scheduled = false;
                slot.last = Some(Instant::now());
            }
            inner.publish(key.0, &key.1).await;
        });
    }

    /// The store, for the disconnect pages.
    fn store(&self) -> &dyn SlackHomeStore {
        &*self.inner.store
    }
}

#[async_trait::async_trait]
impl SlackHome for SlackHomes {
    fn connected(&self, customer_id: Uuid, user_id: String) {
        self.refresh(customer_id, user_id);
    }

    async fn disconnecting(&self, customer_id: Uuid, bot: &SlackBot) {
        let inner = &self.inner;
        let name = match inner.store.customer_name(customer_id).await {
            Ok(Some(name)) => name,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(error = %error, "couldn't read the customer for a Slack Home");
                return;
            }
        };
        let view = view::disconnected(&name);
        match inner
            .slack
            .publish_home(&bot.token, &bot.slack_user_id, &view)
            .await
        {
            Ok(()) | Err(PublishError::BotGone) => {}
            Err(error) => tracing::warn!(
                error = %error,
                connection_id = %bot.connection_id,
                "couldn't publish a disconnected Slack Home"
            ),
        }
    }
}

impl Inner {
    async fn publish(&self, customer_id: Uuid, user_id: &str) {
        let bot = match self.bots.slack_bot(customer_id, user_id).await {
            Ok(Some(bot)) => bot,
            // Connected before Connect's Slack app had a bot: no Home.
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(error = %error, "couldn't read a Slack bot");
                return;
            }
        };
        let state = match self.store.home_state(customer_id, user_id).await {
            Ok(Some(state)) => state,
            Ok(None) => return,
            Err(error) => {
                tracing::warn!(error = %error, "couldn't read a Slack Home");
                return;
            }
        };
        let (link, link_hash) = new_link();
        let view = view::home(&state, &format!("{}/{}", self.link_base, link.as_str()));
        match self
            .slack
            .publish_home(&bot.token, &bot.slack_user_id, &view)
            .await
        {
            // Stored once Slack shows it, so a failed publish leaves the link
            // Slack still shows working.
            Ok(()) => {
                if let Err(error) = self.store.set_link(state.connection_id, &link_hash).await {
                    tracing::warn!(error = %error, "couldn't store a Slack Home's disconnect link");
                }
            }
            Err(PublishError::BotGone) => {
                if let Err(error) = self.bots.forget_slack_bot(bot.connection_id).await {
                    tracing::warn!(error = %error, "couldn't forget a dead Slack bot");
                }
            }
            Err(error) => tracing::warn!(
                error = %error,
                connection_id = %bot.connection_id,
                team_id = %bot.team_id,
                "couldn't publish a Slack Home"
            ),
        }
    }
}

/// A new disconnect link's secret, and the hash of it that's stored.
fn new_link() -> (Zeroizing<String>, [u8; 32]) {
    let mut bytes = Zeroizing::new([0_u8; 32]);
    rand::rng().fill_bytes(&mut *bytes);
    let link = Zeroizing::new(URL_SAFE_NO_PAD.encode(*bytes));
    let hash = link_hash(&link);
    (link, hash)
}

/// The stored hash of a disconnect link.
pub fn link_hash(link: &str) -> [u8; 32] {
    Sha256::digest(link.as_bytes()).into()
}

/// What the disconnect pages need besides the Homes: a way to disconnect.
#[derive(Clone)]
pub struct SlackHomeState {
    pub disconnects: Arc<dyn Disconnects>,
}

/// The disconnect pages a Home's button opens. Public: the link is the
/// credential.
pub fn slack_home_router<S: Clone + Send + Sync + 'static>(state: SlackHomeState) -> Router<S> {
    Router::new()
        .route(
            &format!("{ROUTE}/{{link}}"),
            get(confirm_page).post(disconnect),
        )
        .with_state(state)
}

/// The connection a link names, if it's the newest one its Home showed.
async fn linked(
    homes: Option<&SlackHomes>,
    link: &str,
) -> Result<Option<LinkedConnection>, Response> {
    let Some(homes) = homes else {
        return Ok(None);
    };
    // 32 bytes, unpadded URL-safe base64.
    if link.len() != 43 {
        return Ok(None);
    }
    homes
        .store()
        .linked_connection(&link_hash(link))
        .await
        .map_err(|error| {
            tracing::warn!(error = %error, "couldn't read a Slack Home's disconnect link");
            page(StatusCode::INTERNAL_SERVER_ERROR, failed_page())
        })
}

/// GET never disconnects: Slack and link previews fetch links unasked.
async fn confirm_page(homes: Option<Extension<SlackHomes>>, Path(link): Path<String>) -> Response {
    match linked(homes.as_deref(), &link).await {
        Ok(Some(connection)) => page(StatusCode::OK, confirm_page_html(&connection.customer_name)),
        Ok(None) => page(StatusCode::NOT_FOUND, invalid_link_page()),
        Err(response) => response,
    }
}

async fn disconnect(
    State(state): State<SlackHomeState>,
    homes: Option<Extension<SlackHomes>>,
    Path(link): Path<String>,
) -> Response {
    let connection = match linked(homes.as_deref(), &link).await {
        Ok(Some(connection)) => connection,
        Ok(None) => return page(StatusCode::NOT_FOUND, invalid_link_page()),
        Err(response) => return response,
    };
    match state
        .disconnects
        .disconnect(
            connection.customer_id,
            &connection.external_user_id,
            "slack",
        )
        .await
    {
        Ok(true) => page(StatusCode::OK, disconnected_page(&connection.customer_name)),
        Ok(false) => page(StatusCode::NOT_FOUND, invalid_link_page()),
        Err(error) => {
            tracing::warn!(error = ?error, "Slack disconnect from its Home failed");
            page(StatusCode::INTERNAL_SERVER_ERROR, failed_page())
        }
    }
}

/// The link is in the URL: keep it out of caches and other sites' logs.
fn page(status: StatusCode, html: String) -> Response {
    (
        status,
        [
            (header::CACHE_CONTROL, "no-store"),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        Html(html),
    )
        .into_response()
}

fn confirm_page_html(customer_name: &str) -> String {
    let customer = html_escape(customer_name);
    render::bare(
        "Disconnect Slack",
        &format!(
            r#"<h1>Disconnect Slack from {customer}?</h1>
<p>{customer} and its agents will no longer reach your Slack through Macro Connect, and Connect revokes its Slack token.</p>
<form method="post"><button class="btn" type="submit">Disconnect</button></form>"#
        ),
    )
}

fn disconnected_page(customer_name: &str) -> String {
    let customer = html_escape(customer_name);
    render::bare(
        "Disconnected",
        &format!(
            r#"<h1>Disconnected</h1>
<p>Slack is no longer connected to {customer}. To connect it again, use {customer}.</p>"#
        ),
    )
}

fn invalid_link_page() -> String {
    render::bare(
        "This link is no longer valid",
        r#"<h1>This link is no longer valid</h1>
<p>Your Home in Slack gets a new disconnect link each time it refreshes. Open Macro Connect in Slack and use the Disconnect button there.</p>"#,
    )
}

fn failed_page() -> String {
    render::bare(
        "Couldn't disconnect",
        r#"<h1>Couldn't disconnect</h1>
<p>Something went wrong on our side. Try again from Macro Connect's Home in Slack.</p>"#,
    )
}
