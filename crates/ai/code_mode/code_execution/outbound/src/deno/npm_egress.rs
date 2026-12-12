//! A module's npm downloads in a sandbox: a CONNECT proxy, one per run, that
//! tunnels only to the npm registry. Deno downloads a module's `npm:`
//! imports itself (outside the program's permissions), so in a sandbox with
//! no network this is the one way they leave it; the direct launcher has
//! none, since Deno there reaches the registry straight.

use axum::extract::{Request, State};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use std::sync::Arc;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::Instrument;

use super::launch::EgressListener;

/// The one destination the proxy tunnels to.
pub(crate) const NPM_REGISTRY: &str = "registry.npmjs.org:443";

/// One run's npm proxy, listening until it is stopped or dropped.
pub(crate) struct NpmEgress {
    task: Option<JoinHandle<()>>,
    /// Ends the run's open tunnels.
    stopped: CancellationToken,
}

struct Tunnels {
    stopped: CancellationToken,
    /// Where the tunnel goes; the registry, or a test's server.
    destination: String,
}

impl NpmEgress {
    /// Serve `listener`, tunnelling CONNECTs for the npm registry.
    pub(crate) fn start(listener: EgressListener) -> Self {
        Self::start_to(listener, NPM_REGISTRY.to_owned())
    }

    /// Serve `listener`, tunnelling CONNECTs for the npm registry to
    /// `destination`.
    fn start_to(listener: EgressListener, destination: String) -> Self {
        let stopped = CancellationToken::new();
        let app = axum::Router::new()
            .fallback(connect)
            .with_state(Arc::new(Tunnels {
                stopped: stopped.clone(),
                destination,
            }));
        Self {
            task: Some(super::egress::serve(listener, app)),
            stopped,
        }
    }

    /// Stop listening and end every open tunnel.
    pub(crate) async fn stop(mut self) {
        self.stopped.cancel();
        if let Some(task) = self.task.take() {
            task.abort();
            // An aborted task's error is the abort itself.
            let _ = task.await;
        }
    }
}

impl Drop for NpmEgress {
    fn drop(&mut self) {
        self.stopped.cancel();
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

async fn connect(State(tunnels): State<Arc<Tunnels>>, mut request: Request) -> Response {
    let span = tracing::info_span!(
        "code_execution.npm_egress",
        outcome = tracing::field::Empty,
        bytes_up = tracing::field::Empty,
        bytes_down = tracing::field::Empty,
    );
    let target = request
        .uri()
        .authority()
        .map(|authority| authority.as_str());
    if request.method() != Method::CONNECT || target != Some(NPM_REGISTRY) {
        span.record("outcome", "refused");
        return (
            StatusCode::FORBIDDEN,
            "only CONNECT to the npm registry is allowed",
        )
            .into_response();
    }
    let upgrade = hyper::upgrade::on(&mut request);
    let destination = tunnels.destination.clone();
    let stopped = tunnels.stopped.clone();
    tokio::spawn(
        async move {
            let span = tracing::Span::current();
            let (client, upstream) = tokio::join!(
                upgrade,
                tokio::net::TcpStream::connect(destination.as_str())
            );
            let (Ok(client), Ok(mut upstream)) = (client, upstream) else {
                span.record("outcome", "upstream_error");
                return;
            };
            let mut client = hyper_util::rt::TokioIo::new(client);
            tokio::select! {
                _ = stopped.cancelled() => span.record("outcome", "stopped"),
                copied = tokio::io::copy_bidirectional(&mut client, &mut upstream) => {
                    if let Ok((up, down)) = copied {
                        span.record("bytes_up", up);
                        span.record("bytes_down", down);
                    }
                    span.record("outcome", "tunnelled")
                }
            };
        }
        .instrument(span),
    );
    StatusCode::OK.into_response()
}

#[cfg(test)]
mod test;
