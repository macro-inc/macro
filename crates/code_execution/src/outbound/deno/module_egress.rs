//! A module's only way out: a loopback proxy, one per run. The module's
//! worker may connect only to this listener (its `net` permission names
//! nothing else), and its `fetch` sends each request here with the URL it
//! wants in [`TARGET_HEADER`]. The proxy refuses Macro's hosts (by name, and
//! by the addresses those names resolve to), private and other non-public
//! addresses (after resolving the name, and again in the resolver the
//! connection uses, so a name can't answer public once and private the next
//! time), and URLs with credentials. It follows no redirects: the worker's
//! `fetch` follows them itself, sending each hop back through here.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use futures::TryStreamExt;
use opentelemetry::trace::TraceContextExt;
use public_address::AddressPolicy;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use tokio::task::JoinHandle;
use tracing::Instrument;
use tracing_opentelemetry::OpenTelemetrySpanExt;
use url::{Host, Url};

/// The header carrying the URL a module's request is for.
pub(crate) const TARGET_HEADER: &str = "x-macro-module-url";
/// Set on the proxy's own refusal, with why: the worker's `fetch` throws.
pub(crate) const REFUSED_HEADER: &str = "x-macro-module-refused";
/// Set when the host didn't answer: the worker's `fetch` throws, as it does
/// for a network error.
pub(crate) const FAILED_HEADER: &str = "x-macro-module-failed";

/// How long the addresses Macro's hosts resolve to are kept.
const MACRO_ADDRESSES_TTL: Duration = Duration::from_secs(5 * 60);
/// Longest wait for one of Macro's hosts to resolve.
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(2);

/// Which hosts a module may reach: the public internet, less Macro.
#[derive(Clone, Debug)]
pub struct ModuleEgressPolicy {
    /// Lowercase host names, without a trailing dot; each blocks itself and
    /// every name under it.
    blocked_hosts: BTreeSet<String>,
    addresses: AddressPolicy,
}

impl ModuleEgressPolicy {
    /// Block `blocked_hosts` and every name under each, the addresses they
    /// resolve to, and whatever `addresses` doesn't allow.
    pub fn new(blocked_hosts: impl IntoIterator<Item = String>, addresses: AddressPolicy) -> Self {
        Self {
            blocked_hosts: blocked_hosts
                .into_iter()
                .filter_map(|host| normalized(&host))
                .collect(),
            addresses,
        }
    }

    /// Every host of Macro's services, in development, production and the
    /// environment this runs in (overrides included), public addresses only.
    pub fn macro_hosts() -> Result<Self, macro_service_urls::ServiceUrlVarErr> {
        use macro_service_urls::{ServiceUrls, macro_env::Environment};
        let current = ServiceUrls::new()?;
        let defaults = [Environment::Develop, Environment::Production]
            .map(ServiceUrls::default_for_environment);
        let hosts = defaults
            .iter()
            .chain([&current])
            .flat_map(ServiceUrls::urls)
            .filter_map(|url| Url::parse(url).ok()?.host_str().map(str::to_owned))
            .collect::<Vec<_>>();
        Ok(Self::new(hosts, AddressPolicy::PublicOnly))
    }

    /// Whether `host` is one of the blocked names or under one.
    fn blocks_name(&self, host: &str) -> bool {
        let Some(host) = normalized(host) else {
            return true;
        };
        self.blocked_hosts.iter().any(|blocked| {
            host == *blocked
                || host
                    .strip_suffix(blocked.as_str())
                    .is_some_and(|rest| rest.ends_with('.'))
        })
    }
}

/// `host` lowercased, without IPv6 brackets or a trailing dot.
fn normalized(host: &str) -> Option<String> {
    let host = host
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    (!host.is_empty()).then_some(host)
}

/// The addresses Macro's hosts resolve to, kept for a while per host so a
/// run with a module doesn't wait on DNS each time.
#[derive(Default)]
pub(crate) struct MacroAddresses {
    resolved: tokio::sync::Mutex<HashMap<String, (Instant, Vec<IpAddr>)>>,
}

impl MacroAddresses {
    /// The addresses every host in `hosts` resolves to. A host that doesn't
    /// resolve adds none: its name is still blocked.
    async fn of(&self, hosts: &BTreeSet<String>) -> HashSet<IpAddr> {
        let now = Instant::now();
        let stale: Vec<String> = {
            let resolved = self.resolved.lock().await;
            hosts
                .iter()
                .filter(|host| {
                    resolved
                        .get(*host)
                        .is_none_or(|(at, _)| now.duration_since(*at) > MACRO_ADDRESSES_TTL)
                })
                .cloned()
                .collect()
        };
        let fresh = futures::future::join_all(stale.into_iter().map(|host| async move {
            let addresses = match host.parse::<IpAddr>() {
                Ok(address) => vec![address],
                Err(_) => tokio::time::timeout(
                    RESOLVE_TIMEOUT,
                    tokio::net::lookup_host((host.as_str(), 0)),
                )
                .await
                .ok()
                .and_then(Result::ok)
                .map(|found| found.map(|address| address.ip()).collect())
                .unwrap_or_default(),
            };
            (host, addresses)
        }))
        .await;
        let mut resolved = self.resolved.lock().await;
        for (host, addresses) in fresh {
            resolved.insert(host, (now, addresses));
        }
        hosts
            .iter()
            .filter_map(|host| resolved.get(host))
            .flat_map(|(_, addresses)| addresses.iter().copied())
            .collect()
    }
}

/// One run's rules: the policy plus the run's own SDK hosts, and the
/// addresses all of them resolve to.
struct Rules {
    policy: ModuleEgressPolicy,
    macro_addresses: HashSet<IpAddr>,
}

/// Why the proxy refused a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refusal {
    MacroHost,
    PrivateAddress,
    InvalidUrl,
}

impl Refusal {
    fn label(self) -> &'static str {
        match self {
            Self::MacroHost => "macro_host",
            Self::PrivateAddress => "private_address",
            Self::InvalidUrl => "invalid_url",
        }
    }

    fn message(self) -> &'static str {
        match self {
            Self::MacroHost => {
                "a module can't reach Macro: call the SDK from the program instead, and pass the module what it needs as data"
            }
            Self::PrivateAddress => {
                "a module reaches only the public internet, not private, loopback or link-local addresses"
            }
            Self::InvalidUrl => {
                "a module may fetch only http and https URLs without credentials in them"
            }
        }
    }
}

impl Rules {
    fn address(&self, address: IpAddr) -> Result<(), Refusal> {
        if self.macro_addresses.contains(&address) {
            Err(Refusal::MacroHost)
        } else if !self.policy.addresses.allows(address) {
            Err(Refusal::PrivateAddress)
        } else {
            Ok(())
        }
    }

    /// Refuse `url` by its scheme, credentials and host name, or by its IP
    /// literal; a named host's addresses are checked when it resolves.
    fn url(&self, url: &Url) -> Result<(), Refusal> {
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(Refusal::InvalidUrl);
        }
        match url.host() {
            None => Err(Refusal::InvalidUrl),
            Some(Host::Ipv4(address)) => self.address(IpAddr::V4(address)),
            Some(Host::Ipv6(address)) => self.address(IpAddr::V6(address)),
            Some(Host::Domain(name)) if self.policy.blocks_name(name) => Err(Refusal::MacroHost),
            Some(Host::Domain(_)) => Ok(()),
        }
    }

    fn addresses(&self, addresses: &[SocketAddr]) -> Result<(), Refusal> {
        addresses
            .iter()
            .try_for_each(|address| self.address(address.ip()))
    }
}

/// The connection's resolver: an answer with any refused address is
/// refused whole, so what the proxy connects to is what it checked.
struct GuardedResolver {
    rules: Arc<Rules>,
}

#[derive(Debug, thiserror::Error)]
#[error("the module's request resolved to a refused address")]
struct RefusedResolution;

impl Resolve for GuardedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let rules = self.rules.clone();
        Box::pin(async move {
            // reqwest replaces the port with the URL's before connecting.
            let addresses: Vec<SocketAddr> =
                tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            rules
                .addresses(&addresses)
                .map_err(|_| Box::new(RefusedResolution) as Box<_>)?;
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

/// One run's module proxy, listening until it is stopped or dropped.
pub(crate) struct ModuleEgress {
    /// `127.0.0.1:<port>`, the one address the module's worker may reach.
    pub(crate) address: String,
    task: Option<JoinHandle<()>>,
}

struct Proxy {
    rules: Arc<Rules>,
    client: reqwest::Client,
    /// The run's trace context, each request's parent. Never sent on: the
    /// module's hosts are third parties.
    run: opentelemetry::Context,
}

impl ModuleEgress {
    /// Listen on a fresh loopback port, refusing `policy`'s hosts and the
    /// run's own `sdk_hosts` (base URLs), and what they resolve to.
    pub(crate) async fn start(
        policy: &ModuleEgressPolicy,
        resolved: &MacroAddresses,
        sdk_hosts: impl IntoIterator<Item = &str>,
        trace_headers: &std::collections::BTreeMap<String, String>,
    ) -> std::io::Result<Self> {
        let mut policy = policy.clone();
        policy.blocked_hosts.extend(
            sdk_hosts
                .into_iter()
                .filter_map(|base| Url::parse(base).ok()?.host_str().and_then(normalized)),
        );
        let macro_addresses = resolved.of(&policy.blocked_hosts).await;
        let rules = Arc::new(Rules {
            policy,
            macro_addresses,
        });
        // One client per run, since its resolver holds the run's rules. No
        // overall timeout: a response may stream for as long as the run.
        let client = reqwest::Client::builder()
            .dns_resolver(Arc::new(GuardedResolver {
                rules: rules.clone(),
            }))
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(std::io::Error::other)?;
        let carrier: HashMap<String, String> = trace_headers.clone().into_iter().collect();
        let run = opentelemetry::global::get_text_map_propagator(|propagator| {
            propagator.extract_with_context(&opentelemetry::Context::new(), &carrier)
        });
        let app = axum::Router::new()
            .fallback(forward)
            .with_state(Arc::new(Proxy { rules, client, run }));
        let (port, task) = super::egress::listen(app).await?;
        Ok(Self {
            address: format!("127.0.0.1:{port}"),
            task: Some(task),
        })
    }

    /// Stop listening; a request still in flight ends with the process.
    pub(crate) async fn stop(mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
            // An aborted task's error is the abort itself.
            let _ = task.await;
        }
    }
}

impl Drop for ModuleEgress {
    fn drop(&mut self) {
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

fn refused(refusal: Refusal) -> Response {
    tracing::Span::current().record("outcome", refusal.label());
    tracing::info!(reason = refusal.label(), "refused a module's request");
    let mut response = (StatusCode::FORBIDDEN, refusal.message()).into_response();
    response
        .headers_mut()
        .insert(REFUSED_HEADER, HeaderValue::from_static(refusal.label()));
    response
}

async fn forward(State(proxy): State<Arc<Proxy>>, request: Request) -> Response {
    let span = tracing::info_span!(
        "code_execution.module_egress",
        host = tracing::field::Empty,
        method = %request.method(),
        status = tracing::field::Empty,
        outcome = tracing::field::Empty,
        upstream_ms = tracing::field::Empty,
    );
    if proxy.run.span().span_context().is_valid() {
        let _ = span.set_parent(proxy.run.clone());
    }
    async move {
        let Some(url) = request
            .headers()
            .get(TARGET_HEADER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| Url::parse(value).ok())
        else {
            return refused(Refusal::InvalidUrl);
        };
        if let Some(host) = url.host_str() {
            tracing::Span::current().record("host", host);
        }
        if let Err(refusal) = proxy.rules.url(&url) {
            return refused(refusal);
        }
        // Resolve once here to say why a name is refused; the connection's
        // resolver checks again, and decides.
        if let Some(Host::Domain(name)) = url.host() {
            let port = url.port_or_known_default().unwrap_or(443);
            match tokio::net::lookup_host((name, port)).await {
                Ok(addresses) => {
                    let addresses: Vec<SocketAddr> = addresses.collect();
                    if let Err(refusal) = proxy.rules.addresses(&addresses) {
                        return refused(refusal);
                    }
                }
                Err(_) => return failed("did_not_resolve"),
            }
        }
        let method = request.method().clone();
        let mut headers = super::egress::end_to_end(request.headers());
        headers.remove(TARGET_HEADER);
        let body = reqwest::Body::wrap_stream(request.into_body().into_data_stream());
        let started = Instant::now();
        let answer = proxy
            .client
            .request(method, url)
            .headers(headers)
            .body(body)
            .send()
            .await;
        let span = tracing::Span::current();
        span.record("upstream_ms", started.elapsed().as_millis() as u64);
        match answer {
            Ok(answer) => {
                span.record("outcome", "forwarded");
                span.record("status", answer.status().as_u16());
                let mut response = Response::builder().status(answer.status());
                // A host can't make its answer read as the proxy's refusal.
                let mut headers = super::egress::end_to_end(answer.headers());
                headers.remove(REFUSED_HEADER);
                headers.remove(FAILED_HEADER);
                for (name, value) in &headers {
                    response = response.header(name, value);
                }
                let body = answer.bytes_stream().map_err(std::io::Error::other);
                response
                    .body(Body::from_stream(body))
                    .unwrap_or_else(|_| failed("invalid_response"))
            }
            Err(error) => {
                let refusal = std::error::Error::source(&error)
                    .into_iter()
                    .flat_map(|source| std::iter::successors(Some(source), |e| e.source()))
                    .any(|source| source.is::<RefusedResolution>());
                if refusal {
                    // It answered public when checked, then not.
                    return refused(Refusal::PrivateAddress);
                }
                failed("upstream_error")
            }
        }
    }
    .instrument(span)
    .await
}

fn failed(outcome: &'static str) -> Response {
    tracing::Span::current().record("outcome", outcome);
    tracing::Span::current().record("status", StatusCode::BAD_GATEWAY.as_u16());
    let mut response = (StatusCode::BAD_GATEWAY, "the host did not answer").into_response();
    response
        .headers_mut()
        .insert(FAILED_HEADER, HeaderValue::from_static(outcome));
    response
}

#[cfg(test)]
mod test;
