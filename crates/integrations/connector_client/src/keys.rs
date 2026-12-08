//! The connector's public keys, which sign the events it pushes, fetched
//! from its `GET /jwks.json` instead of pinned: kept 10 minutes, refetched
//! early for an unknown `kid` at most once a minute, and the last good set
//! kept when a refetch fails. Keys are parsed and checked by `jsonwebtoken`.

use cached::{Cached as _, CloneCached as _, TimedCache};
use jsonwebtoken::jwk::JwkSet;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use url::Url;

#[cfg(test)]
mod test;

/// No key set can be offered: none was ever fetched and a fetch failed.
#[derive(Debug, thiserror::Error)]
#[error("the connector's keys are unavailable: {0}")]
pub struct KeysUnavailable(String);

/// The cached set and when it was last fetched.
type Held = (TimedCache<(), Arc<JwkSet>>, Option<Instant>);

/// The connector's key set at `url`, cached.
pub struct ConnectorKeys {
    url: Url,
    http: reqwest::Client,
    refetch_after: Duration,
    cache: Mutex<Held>,
}

impl ConnectorKeys {
    /// The set at `url` (`{connector API origin}/jwks.json`): kept 10
    /// minutes, refetched for an unknown `kid` at most once a minute.
    pub fn new(url: Url) -> Result<Self, reqwest::Error> {
        Self::with_timing(url, Duration::from_secs(600), Duration::from_secs(60))
    }

    /// As [`Self::new`], keeping a set `ttl` and refetching for an unknown
    /// `kid` at most once per `refetch_after`.
    pub fn with_timing(
        url: Url,
        ttl: Duration,
        refetch_after: Duration,
    ) -> Result<Self, reqwest::Error> {
        let http = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(5))
            .build()?;
        Ok(Self {
            url,
            http,
            refetch_after,
            cache: Mutex::new((TimedCache::with_lifespan(ttl.as_secs()), None)),
        })
    }

    /// A set to verify a token signed under `kid` with.
    pub async fn for_kid(&self, kid: &str) -> Result<Arc<JwkSet>, KeysUnavailable> {
        let mut guard = self.cache.lock().await;
        let (cache, last_fetch) = &mut *guard;
        let (held, expired) = cache.cache_get_expired(&());
        let may_refetch = last_fetch.is_none_or(|at| at.elapsed() >= self.refetch_after);
        if let Some(set) = &held
            && !expired
            && (set.find(kid).is_some() || !may_refetch)
        {
            return Ok(set.clone());
        }
        *last_fetch = Some(Instant::now());
        match self.fetch().await {
            Ok(set) => {
                cache.cache_set((), set.clone());
                Ok(set)
            }
            Err(error) => {
                let Some(set) = held else {
                    return Err(KeysUnavailable(error.without_url().to_string()));
                };
                tracing::warn!(error = %error.without_url(), "could not refetch the connector's keys; keeping the last set");
                cache.cache_set((), set.clone());
                Ok(set)
            }
        }
    }

    async fn fetch(&self) -> Result<Arc<JwkSet>, reqwest::Error> {
        let set = self
            .http
            .get(self.url.clone())
            .send()
            .await?
            .error_for_status()?
            .json::<JwkSet>()
            .await?;
        Ok(Arc::new(set))
    }
}
