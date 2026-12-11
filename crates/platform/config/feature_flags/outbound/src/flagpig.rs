//! flagPig (`tooling/flagpig`): the local stack's on/off flag server.
//!
//! Every load is one `GET /api/flags`, the same answer for every user and
//! service. flagPig serves exactly the flags declared in `feature-flags.json`;
//! a key it doesn't list is missing (off).

use feature_flags_core::FeatureFlags;
use feature_flags_core::FlagSnapshot;
use feature_flags_core::FlagValue;
use feature_flags_core::ServiceContext;
use feature_flags_core::ServiceFeatureFlags;
use macro_user_id::user_id::MacroUserIdStr;
use reqwest::{Client, Url};
use rootcause::Report;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tracing::Instrument;

#[cfg(test)]
mod test;

/// Reads flags from one flagPig. Clone to share the HTTP pool.
#[derive(Clone)]
pub struct FlagPigFeatureFlags {
    inner: Arc<Inner>,
}

struct Inner {
    client: Client,
    origin: Url,
    timeout: Duration,
}

impl FlagPigFeatureFlags {
    /// `origin` is flagPig's HTTP(S) origin (`FlagPigUrl`), with no path,
    /// query or credentials; `timeout`, nonzero, bounds each load.
    pub fn new(origin: &str, timeout: Duration) -> Result<Self, Report> {
        let origin = crate::posthog::parse_origin(origin, "flagPig")?;
        if timeout.is_zero() || std::time::Instant::now().checked_add(timeout).is_none() {
            return Err(rootcause::report!(
                "flagPig timeout must be positive and finite"
            ));
        }
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map_err(|error| LoadError::Transport(error.without_url()))?;
        Ok(Self {
            inner: Arc::new(Inner {
                client,
                origin,
                timeout,
            }),
        })
    }

    async fn fetch(&self) -> Result<FlagSnapshot, Report> {
        let span =
            tracing::info_span!("feature_flags.flagpig_load", flags = tracing::field::Empty,);
        let load = async {
            let mut url = self.inner.origin.clone();
            url.set_path("/api/flags");
            let mut headers = reqwest::header::HeaderMap::new();
            macro_tower_layers::inject_trace_headers(&mut headers);
            let response = self
                .inner
                .client
                .get(url)
                .headers(headers)
                .send()
                .await
                .map_err(|error| LoadError::Transport(error.without_url()))?;
            if !response.status().is_success() {
                return Err(LoadError::HttpStatus(response.status().as_u16()));
            }
            let body = response
                .bytes()
                .await
                .map_err(|error| LoadError::Transport(error.without_url()))?;
            serde_json::from_slice::<FlagsResponse>(&body).map_err(|_| LoadError::MalformedResponse)
        };
        let response = tokio::time::timeout(self.inner.timeout, load.instrument(span.clone()))
            .await
            .map_err(|_| LoadError::Timeout)??;
        span.record("flags", response.flags.len());
        Ok(FlagSnapshot::new(
            response
                .flags
                .into_iter()
                .map(|(key, enabled)| (key, FlagValue::Boolean(enabled))),
        ))
    }
}

impl FeatureFlags for FlagPigFeatureFlags {
    /// flagPig answers the same flags for everyone, so the user is unused.
    async fn load(&self, _user_id: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, Report> {
        self.fetch().await
    }
}

impl ServiceFeatureFlags for FlagPigFeatureFlags {
    async fn load_service(&self, _context: ServiceContext) -> Result<FlagSnapshot, Report> {
        self.fetch().await
    }
}

#[derive(Debug, thiserror::Error)]
enum LoadError {
    #[error("flagPig transport failed")]
    Transport(#[source] reqwest::Error),
    #[error("flagPig returned HTTP status {0}")]
    HttpStatus(u16),
    #[error("flagPig returned a malformed flags response")]
    MalformedResponse,
    #[error("flagPig flag load timed out")]
    Timeout,
}

/// `GET /api/flags`.
#[derive(Deserialize)]
struct FlagsResponse {
    flags: HashMap<String, bool>,
}
