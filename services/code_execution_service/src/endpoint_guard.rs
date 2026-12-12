//! [`EndpointGuard`]: refuses a run whose SDK hosts aren't among the ones
//! this service computes itself (`code_execution_core::sdk_endpoints`), so a
//! request can't point a run's forwarder anywhere else.
//!
//! The harness and the service deploy separately, so their host maps can
//! briefly differ by a host added or removed: a run naming fewer of the
//! service's hosts still runs. A host the service doesn't know, a different
//! URL for one it does, or a different web app origin is refused.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use code_execution_environment_core::{
    CheckError, CheckReport, CheckRequest, Endpoints, ExecutionEnvironment, Frames, RunRequest,
    StartError,
};
use tokio_util::sync::CancellationToken;

/// How often a mismatch between the harness's and the service's host maps is
/// logged: it lasts a deploy window, and every run would repeat it.
const MISMATCH_LOG_INTERVAL: Duration = Duration::from_secs(60);

/// Passes only runs whose `context.endpoints` are a subset of `endpoints`
/// with the same web app origin.
pub struct EndpointGuard {
    inner: Arc<dyn ExecutionEnvironment>,
    endpoints: Endpoints,
    last_logged: Mutex<Option<Instant>>,
}

/// How a run's endpoints compare with the service's.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Comparison {
    /// The same hosts and origin.
    Equal,
    /// Fewer of the service's hosts, each with the service's URL.
    Subset,
    /// A host the service doesn't know, a different URL or origin.
    Foreign,
}

impl EndpointGuard {
    /// Guard `inner` with the service's own `endpoints`.
    pub fn new(inner: Arc<dyn ExecutionEnvironment>, endpoints: Endpoints) -> Self {
        Self {
            inner,
            endpoints,
            last_logged: Mutex::new(None),
        }
    }

    pub(crate) fn compare(&self, requested: &Endpoints) -> Comparison {
        if *requested == self.endpoints {
            return Comparison::Equal;
        }
        let known = requested.web_app_url == self.endpoints.web_app_url
            && requested
                .hosts
                .iter()
                .all(|(host, url)| self.endpoints.hosts.get(host) == Some(url));
        if known {
            Comparison::Subset
        } else {
            Comparison::Foreign
        }
    }

    /// Log which hosts differ (never their URLs), at most once a minute.
    fn log_mismatch(&self, requested: &Endpoints, comparison: &Comparison) {
        let now = Instant::now();
        {
            let mut last = self
                .last_logged
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if last.is_some_and(|at| now.duration_since(at) < MISMATCH_LOG_INTERVAL) {
                return;
            }
            *last = Some(now);
        }
        let differing: Vec<&str> = self
            .endpoints
            .hosts
            .keys()
            .chain(requested.hosts.keys())
            .filter(|host| self.endpoints.hosts.get(*host) != requested.hosts.get(*host))
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let web_app_url_differs = self.endpoints.web_app_url != requested.web_app_url;
        match comparison {
            Comparison::Foreign => tracing::warn!(
                hosts = differing.join(","),
                web_app_url_differs,
                "refused runs whose SDK hosts are not this service's"
            ),
            Comparison::Subset | Comparison::Equal => tracing::info!(
                hosts = differing.join(","),
                "running runs that name fewer SDK hosts than this service"
            ),
        }
    }
}

#[async_trait]
impl ExecutionEnvironment for EndpointGuard {
    async fn run(
        &self,
        request: RunRequest,
        cancel: CancellationToken,
    ) -> Result<Frames, StartError> {
        match self.compare(&request.context.endpoints) {
            Comparison::Equal => {}
            comparison @ Comparison::Subset => {
                self.log_mismatch(&request.context.endpoints, &comparison);
            }
            comparison @ Comparison::Foreign => {
                self.log_mismatch(&request.context.endpoints, &comparison);
                return Err(StartError::InvalidRequest(
                    "SDK endpoints differ from the service's",
                ));
            }
        }
        self.inner.run(request, cancel).await
    }

    async fn check(&self, request: CheckRequest) -> Result<CheckReport, CheckError> {
        self.inner.check(request).await
    }
}

#[cfg(test)]
mod test;
