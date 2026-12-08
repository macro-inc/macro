//! Drafts ahead of time: for a thread whose new mail Focus says needs a
//! reply, ask the email service to draft one as the thread's owner, when the
//! owner has Draft reply. The email service decides whether the owner turned
//! drafts ahead of time on, keeps to the day's cap, and never writes over a
//! draft; this only asks, off the classification path.

use feature_flags_core::FeatureFlags;
use feature_flags_outbound::posthog_local::PostHogLocalFeatureFlags;
use macro_authorization_inbound::{INTERNAL_API_KEY_HEADER, INTERNAL_MACRO_USER_ID_HEADER};
use macro_user_id::user_id::MacroUserIdStr;
use reqwest::{Client, Url, header::HeaderValue};
use rootcause::Report;
use std::{sync::Arc, time::Duration};
use tokio::sync::Semaphore;
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use tracing::Instrument;
use uuid::Uuid;

#[cfg(test)]
mod test;

/// Drafts asked for at once; each holds a model call of several seconds.
const MAX_CONCURRENT_DRAFTS: usize = 4;
/// Drafts asked for or waiting their turn. Past it a request is dropped, as a
/// failed one is: when mail needing replies arrives faster than drafts are
/// written, the wait would only grow.
const MAX_PENDING_DRAFTS: usize = 64;
/// Past the email service's own 30 s wait on the writer.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(45);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);

/// Draft reply's rollout, which the email service checks too.
pub const DRAFT_REPLY_FLAG: &str = "enable-email-draft-reply";

/// Whose threads may be drafted ahead of time.
#[derive(Clone)]
pub enum AheadRollout {
    /// Everyone: a local stack, as the email service has it there.
    Everyone,
    /// Owners with [`DRAFT_REPLY_FLAG`], evaluated locally from definitions
    /// polled for this flag alone, so it can never fail Focus's own flag reads.
    Flagged(PostHogLocalFeatureFlags),
}

impl AheadRollout {
    async fn allows(&self, owner: &MacroUserIdStr<'_>) -> bool {
        match self {
            Self::Everyone => true,
            Self::Flagged(flags) => flags
                .load(owner)
                .await
                .inspect_err(|error| {
                    tracing::warn!(?error, "draft reply flag unreadable; not asking");
                })
                .is_ok_and(|snapshot| snapshot.is_enabled(DRAFT_REPLY_FLAG)),
        }
    }
}

/// Asks the email service for drafts written ahead of time.
#[derive(Clone)]
pub struct AheadDrafts {
    inner: Arc<Inner>,
}

struct Inner {
    client: Client,
    base: Url,
    key: HeaderValue,
    rollout: AheadRollout,
    slots: Arc<Semaphore>,
    pending: Arc<Semaphore>,
    tracker: TaskTracker,
    shutdown: CancellationToken,
}

impl AheadDrafts {
    /// Call the email service at `base` with the internal `key` for owners
    /// `rollout` allows; requests run on `tracker` and stop at `shutdown`. No
    /// retries: a repeated request could repeat a model call, and the next new
    /// message asks again.
    pub fn new(
        base: &str,
        key: &str,
        rollout: AheadRollout,
        tracker: TaskTracker,
        shutdown: CancellationToken,
    ) -> Result<Self, Report> {
        Self::with_pending_limit(base, key, rollout, tracker, shutdown, MAX_PENDING_DRAFTS)
    }

    fn with_pending_limit(
        base: &str,
        key: &str,
        rollout: AheadRollout,
        tracker: TaskTracker,
        shutdown: CancellationToken,
        pending: usize,
    ) -> Result<Self, Report> {
        let base = Url::parse(&format!("{}/", base.trim_end_matches('/')))?;
        let mut key = HeaderValue::from_str(key)?;
        key.set_sensitive(true);
        let client = Client::builder()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()?;
        Ok(Self {
            inner: Arc::new(Inner {
                client,
                base,
                key,
                rollout,
                slots: Arc::new(Semaphore::new(MAX_CONCURRENT_DRAFTS)),
                pending: Arc::new(Semaphore::new(pending)),
                tracker,
                shutdown,
            }),
        })
    }

    /// Ask for a draft for `owner`'s thread in the background, in the
    /// current trace, unless too many already wait.
    pub fn request(&self, owner: MacroUserIdStr<'static>, thread_id: Uuid) {
        let Ok(place) = Arc::clone(&self.inner.pending).try_acquire_owned() else {
            tracing::warn!(%thread_id, "too many drafts ahead of time waiting; dropped one");
            return;
        };
        let inner = Arc::clone(&self.inner);
        let span = tracing::info_span!(
            "email_focus.draft_ahead",
            %thread_id,
            outcome = tracing::field::Empty,
        );
        self.inner.tracker.spawn(
            async move {
                let _place = place;
                let request = async {
                    if !inner.rollout.allows(&owner).await {
                        tracing::Span::current().record("outcome", "not_enabled");
                        return;
                    }
                    let Ok(_slot) = Arc::clone(&inner.slots).acquire_owned().await else {
                        return;
                    };
                    let outcome = inner.send(&owner, thread_id).await;
                    tracing::Span::current().record("outcome", outcome.as_str());
                };
                tokio::select! {
                    () = inner.shutdown.cancelled() => {}
                    () = request => {}
                }
            }
            .instrument(span),
        );
    }
}

impl Inner {
    async fn send(&self, owner: &MacroUserIdStr<'static>, thread_id: Uuid) -> String {
        let Ok(url) = self
            .base
            .join(&format!("internal/threads/{thread_id}/draft-reply"))
        else {
            return "bad_url".to_owned();
        };
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = self
            .client
            .post(url)
            .headers(headers)
            .header(INTERNAL_API_KEY_HEADER, self.key.clone())
            .header(INTERNAL_MACRO_USER_ID_HEADER, owner.as_ref())
            .send()
            .await;
        match response {
            Ok(response) if response.status().is_success() => response
                .json::<serde_json::Value>()
                .await
                .ok()
                .and_then(|body| {
                    body.get("reason")
                        .and_then(serde_json::Value::as_str)
                        .or_else(|| body.get("outcome").and_then(serde_json::Value::as_str))
                        .map(str::to_owned)
                })
                .unwrap_or_else(|| "unknown".to_owned()),
            Ok(response) => {
                // The status alone: a body can quote the mail.
                tracing::warn!(status = %response.status(), "draft ahead of time refused");
                format!("status_{}", response.status().as_u16())
            }
            Err(error) => {
                tracing::warn!(timeout = error.is_timeout(), "draft ahead of time failed");
                "failed".to_owned()
            }
        }
    }
}
