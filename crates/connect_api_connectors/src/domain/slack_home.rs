//! Users' App Homes in Slack: what's true about their Slack connection through
//! Connect, and their agents' recent tool calls, published with the
//! workspace's bot token whenever it changes, with a link to disconnect.
//! Connect publishes Homes itself: Slack sends it no events.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock, PoisonError, Weak},
    time::{Duration, Instant},
};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::RngCore as _;
use sha2::{Digest as _, Sha256};
use tracing::{Instrument as _, field::Empty};
use url::Url;
use uuid::Uuid;
use zeroize::Zeroizing;

use super::{
    models::{LinkedConnection, PublishError},
    ports::{SlackHomeStore, SlackPublisher},
};
use connect_core::domain::{
    Error,
    ports::{Disconnects, SlackBot, SlackBots, SlackHome},
};

pub mod view;

/// At most one publish per connection in this window. A change inside it is
/// published when it ends.
const WINDOW: Duration = Duration::from_secs(20);
/// Where a disconnect link points, before its secret.
pub const ROUTE: &str = "/v1/slack/home";
/// A disconnect link's secret: 32 bytes, unpadded URL-safe base64.
const LINK_LENGTH: usize = 43;

/// The OAuth service as the Homes' bot source. The service holds the Homes,
/// so this holds it weakly, set once the service exists.
#[derive(Default)]
pub struct OAuthBots(OnceLock<Weak<dyn SlackBots>>);

impl OAuthBots {
    /// Points at the OAuth service, once it exists.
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
    publisher: Arc<dyn SlackPublisher>,
    bots: Arc<dyn SlackBots>,
    /// The disconnect link's base: the public URL and [`ROUTE`].
    link_base: String,
    window: Duration,
    slots: Mutex<HashMap<(Uuid, String), Slot>>,
}

impl SlackHomes {
    /// Over the store, a publisher (Slack's Web API), the bots and the
    /// public URL disconnect links start with.
    pub fn new(
        store: Arc<dyn SlackHomeStore>,
        publisher: Arc<dyn SlackPublisher>,
        bots: Arc<dyn SlackBots>,
        public_url: &Url,
    ) -> Self {
        Self::with_window(store, publisher, bots, public_url, WINDOW)
    }

    /// [`Self::new`] with another debounce window.
    pub fn with_window(
        store: Arc<dyn SlackHomeStore>,
        publisher: Arc<dyn SlackPublisher>,
        bots: Arc<dyn SlackBots>,
        public_url: &Url,
        window: Duration,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                store,
                publisher,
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
        let span = following(tracing::info_span!(
            parent: None,
            "connect.slack_home.record_call",
            customer_id = %customer_id,
            outcome = Empty
        ));
        tokio::spawn(
            async move {
                let recorded = homes
                    .inner
                    .store
                    .record_call(customer_id, &user_id, &app_id, &tool, ok)
                    .await;
                let outcome = match recorded {
                    Ok(()) if app_id == "slack" => {
                        homes.refresh(customer_id, user_id);
                        "recorded"
                    }
                    Ok(()) => "recorded",
                    Err(error) => {
                        tracing::warn!(
                            error = %error,
                            app_id = %app_id,
                            "couldn't record a tool call"
                        );
                        "failed"
                    }
                };
                tracing::Span::current().record("outcome", outcome);
            }
            .instrument(span),
        );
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
        let span = following(tracing::info_span!(
            parent: None,
            "connect.slack_home.publish",
            customer_id = %key.0,
            outcome = Empty
        ));
        tokio::spawn(
            async move {
                tokio::time::sleep(delay).await;
                {
                    let mut slots = inner.slots.lock().unwrap_or_else(PoisonError::into_inner);
                    let slot = slots.entry(key.clone()).or_default();
                    slot.scheduled = false;
                    slot.last = Some(Instant::now());
                }
                let outcome = inner.publish(key.0, &key.1).await;
                tracing::Span::current().record("outcome", outcome);
            }
            .instrument(span),
        );
    }

    /// The connection a disconnect link names, if it's the newest one its
    /// Home showed. A failed read is logged.
    pub async fn linked(&self, link: &str) -> Result<Option<LinkedConnection>, Error> {
        if link.len() != LINK_LENGTH {
            return Ok(None);
        }
        self.inner
            .store
            .linked_connection(&link_hash(link))
            .await
            .inspect_err(|error| {
                tracing::warn!(error = %error, "couldn't read a Slack Home's disconnect link");
            })
    }

    /// Disconnects the Slack connection a link names, as deleting it
    /// through the API does. A failed disconnect is logged.
    pub async fn disconnect_from_home(
        &self,
        link: &str,
        disconnects: &dyn Disconnects,
    ) -> Result<Disconnected, Error> {
        let Some(connection) = self.linked(link).await? else {
            return Ok(Disconnected::InvalidLink);
        };
        let disconnected = disconnects
            .disconnect(
                connection.customer_id,
                &connection.external_user_id,
                "slack",
            )
            .await
            .inspect_err(|error| {
                tracing::warn!(error = ?error, "Slack disconnect from its Home failed");
            })?;
        Ok(if disconnected {
            Disconnected::Done {
                customer_name: connection.customer_name,
            }
        } else {
            Disconnected::InvalidLink
        })
    }
}

/// What a disconnect from a Home's link came to.
#[derive(Debug, PartialEq, Eq)]
pub enum Disconnected {
    /// Disconnected from this customer.
    Done {
        /// The customer's name, for the page.
        customer_name: String,
    },
    /// The link is stale, or names nothing connected.
    InvalidLink,
}

/// A Home's background work is its own trace root that follows from the
/// span that started it, so a request's span still closes on time. One-shot
/// tasks, not loops, so CS-61's `TaskTracker` doesn't apply.
fn following(span: tracing::Span) -> tracing::Span {
    span.follows_from(tracing::Span::current());
    span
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
            .publisher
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
    /// Publishes the user's Home: what happened, as one word for the span.
    async fn publish(&self, customer_id: Uuid, user_id: &str) -> &'static str {
        let bot = match self.bots.slack_bot(customer_id, user_id).await {
            Ok(Some(bot)) => bot,
            // Connected before Connect's Slack app had a bot: no Home.
            Ok(None) => return "no_bot",
            Err(error) => {
                tracing::warn!(error = %error, "couldn't read a Slack bot");
                return "failed";
            }
        };
        let state = match self.store.home_state(customer_id, user_id).await {
            Ok(Some(state)) => state,
            Ok(None) => return "no_home",
            Err(error) => {
                tracing::warn!(error = %error, "couldn't read a Slack Home");
                return "failed";
            }
        };
        let (link, link_hash) = new_link();
        let view = view::home(&state, &format!("{}/{}", self.link_base, link.as_str()));
        match self
            .publisher
            .publish_home(&bot.token, &bot.slack_user_id, &view)
            .await
        {
            // Stored once Slack shows it, so a failed publish leaves the link
            // Slack still shows working.
            Ok(()) => {
                if let Err(error) = self.store.set_link(state.connection_id, &link_hash).await {
                    tracing::warn!(error = %error, "couldn't store a Slack Home's disconnect link");
                }
                "published"
            }
            Err(PublishError::BotGone) => {
                if let Err(error) = self.bots.forget_slack_bot(bot.connection_id).await {
                    tracing::warn!(error = %error, "couldn't forget a dead Slack bot");
                }
                "bot_gone"
            }
            Err(error) => {
                tracing::warn!(
                    error = %error,
                    connection_id = %bot.connection_id,
                    team_id = %bot.team_id,
                    "couldn't publish a Slack Home"
                );
                "failed"
            }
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
