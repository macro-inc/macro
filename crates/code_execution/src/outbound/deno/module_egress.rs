//! A module's only way out: a loopback proxy, one per run. The module's
//! worker may connect only to this listener (its `net` permission names
//! nothing else), and its `fetch` sends each request here with the URL it
//! wants in [`TARGET_HEADER`]. The proxy refuses Macro's hosts (by name, and
//! by the addresses those names resolve to), private and other non-public
//! addresses (after resolving the name, and again in the resolver the
//! connection uses, so a name can't answer public once and private the next
//! time), and URLs with credentials. It follows no redirects: the worker's
//! `fetch` follows them itself, sending each hop back through here. A run's
//! module makes a bounded number of requests, each bounded in time, and
//! reads a bounded number of response bytes, per response and in all.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use futures::StreamExt;
use futures::future::BoxFuture;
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

/// Resolves a name and port to socket addresses.
type ResolveFn =
    dyn Fn(String, u16) -> BoxFuture<'static, std::io::Result<Vec<SocketAddr>>> + Send + Sync;

/// How the proxy resolves a module's host names: the system's resolver,
/// or a fixed table in tests.
#[derive(Clone)]
struct NameResolver(Arc<ResolveFn>);

impl NameResolver {
    fn system() -> Self {
        Self(Arc::new(|name, port| {
            Box::pin(async move {
                Ok(tokio::net::lookup_host((name.as_str(), port))
                    .await?
                    .collect())
            })
        }))
    }

    async fn resolve(&self, name: &str, port: u16) -> std::io::Result<Vec<SocketAddr>> {
        (self.0)(name.to_owned(), port).await
    }
}

impl std::fmt::Debug for NameResolver {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("NameResolver")
    }
}

/// Which hosts a module may reach: the public internet, less Macro.
#[derive(Clone, Debug)]
pub struct ModuleEgressPolicy {
    /// Lowercase host names, without a trailing dot; each blocks itself and
    /// every name under it.
    blocked_hosts: BTreeSet<String>,
    addresses: AddressPolicy,
    resolver: NameResolver,
}

/// What one run's module may use of the network.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ModuleEgressLimits {
    /// Requests the module may send through the proxy, redirect hops included.
    pub(crate) max_requests: u32,
    /// Bytes of one response's body.
    pub(crate) max_response_bytes: u64,
    /// Bytes of every response body together.
    pub(crate) max_total_response_bytes: u64,
    /// Longest one request may take, its response body included.
    pub(crate) request_timeout: Duration,
}

impl From<&crate::domain::Limits> for ModuleEgressLimits {
    fn from(limits: &crate::domain::Limits) -> Self {
        Self {
            max_requests: limits.max_module_requests,
            max_response_bytes: limits.max_module_response_bytes,
            max_total_response_bytes: limits.max_module_total_response_bytes,
            request_timeout: limits.module_request_timeout,
        }
    }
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
            resolver: NameResolver::system(),
        }
    }

    /// Resolve names from `table` (name to addresses) instead of DNS; a
    /// name not in it doesn't resolve.
    #[cfg(test)]
    pub(crate) fn resolving_from(mut self, table: HashMap<String, Vec<IpAddr>>) -> Self {
        let table = Arc::new(table);
        self.resolver = NameResolver(Arc::new(move |name, port| {
            let found = table.get(&name).cloned();
            Box::pin(async move {
                found
                    .map(|addresses| {
                        addresses
                            .into_iter()
                            .map(|address| SocketAddr::new(address, port))
                            .collect()
                    })
                    .ok_or_else(|| std::io::Error::other("no such name"))
            })
        }));
        self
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
    TooManyRequests,
    ResponseTooLarge,
}

impl Refusal {
    fn label(self) -> &'static str {
        match self {
            Self::MacroHost => "macro_host",
            Self::PrivateAddress => "private_address",
            Self::InvalidUrl => "invalid_url",
            Self::TooManyRequests => "request_limit",
            Self::ResponseTooLarge => "response_too_large",
        }
    }

    fn message(self, limits: &ModuleEgressLimits) -> String {
        match self {
            Self::MacroHost => {
                "a module can't reach Macro: call the SDK from the program instead, and pass the module what it needs as data".to_owned()
            }
            Self::PrivateAddress => {
                "a module reaches only the public internet, not private, loopback or link-local addresses".to_owned()
            }
            Self::InvalidUrl => {
                "a module may fetch only http and https URLs without credentials in them".to_owned()
            }
            Self::TooManyRequests => format!(
                "a module may make at most {} requests in one run, redirects included: fetch fewer, larger pages",
                limits.max_requests
            ),
            Self::ResponseTooLarge => format!(
                "a module may read at most {} bytes from one response and {} bytes in one run: ask for less (a range, a page, a filter)",
                limits.max_response_bytes, limits.max_total_response_bytes
            ),
        }
    }
}

/// `url`'s scheme, host and port, without its path, query or credentials,
/// which may carry secrets: what a module's request span names.
fn destination(url: &Url) -> Option<String> {
    let host = match url.host()? {
        Host::Ipv6(address) => format!("[{address}]"),
        host => host.to_string(),
    };
    let port = url.port_or_known_default()?;
    Some(format!("{}://{host}:{port}", url.scheme()))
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
    resolver: NameResolver,
}

#[derive(Debug, thiserror::Error)]
#[error("the module's request resolved to a refused address")]
struct RefusedResolution;

impl Resolve for GuardedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let rules = self.rules.clone();
        let resolver = self.resolver.clone();
        Box::pin(async move {
            // reqwest replaces the port with the URL's before connecting.
            let addresses = resolver.resolve(name.as_str(), 0).await?;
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
    resolver: NameResolver,
    client: reqwest::Client,
    /// The run's trace context, each request's parent. Never sent on: the
    /// module's hosts are third parties.
    run: opentelemetry::Context,
    limits: ModuleEgressLimits,
    /// Requests the module has sent so far.
    requests: AtomicU32,
    /// Response body bytes the module has read so far.
    response_bytes: Arc<AtomicU64>,
}

impl ModuleEgress {
    /// Listen on a fresh loopback port, refusing `policy`'s hosts and the
    /// run's own `sdk_hosts` (base URLs), and what they resolve to.
    pub(crate) async fn start(
        policy: &ModuleEgressPolicy,
        resolved: &MacroAddresses,
        sdk_hosts: impl IntoIterator<Item = &str>,
        trace_headers: &std::collections::BTreeMap<String, String>,
        limits: ModuleEgressLimits,
    ) -> std::io::Result<Self> {
        let mut policy = policy.clone();
        policy.blocked_hosts.extend(
            sdk_hosts
                .into_iter()
                .filter_map(|base| Url::parse(base).ok()?.host_str().and_then(normalized)),
        );
        let macro_addresses = resolved.of(&policy.blocked_hosts).await;
        let resolver = policy.resolver.clone();
        let rules = Arc::new(Rules {
            policy,
            macro_addresses,
        });
        // One client per run, since its resolver holds the run's rules. Each
        // request's own timeout bounds it, its body included.
        let client = reqwest::Client::builder()
            .dns_resolver(Arc::new(GuardedResolver {
                rules: rules.clone(),
                resolver: resolver.clone(),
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
            .with_state(Arc::new(Proxy {
                rules,
                resolver,
                client,
                run,
                limits,
                requests: AtomicU32::new(0),
                response_bytes: Arc::new(AtomicU64::new(0)),
            }));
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

fn refused(refusal: Refusal, limits: &ModuleEgressLimits) -> Response {
    let span = tracing::Span::current();
    span.record("outcome", refusal.label());
    span.record("refusal", refusal.label());
    tracing::info!(reason = refusal.label(), "refused a module's request");
    let mut response = (StatusCode::FORBIDDEN, refusal.message(limits)).into_response();
    response
        .headers_mut()
        .insert(REFUSED_HEADER, HeaderValue::from_static(refusal.label()));
    response
}

async fn forward(State(proxy): State<Arc<Proxy>>, request: Request) -> Response {
    let span = tracing::info_span!(
        "code_execution.module_egress",
        host = tracing::field::Empty,
        destination = tracing::field::Empty,
        method = %request.method(),
        request_number = tracing::field::Empty,
        status = tracing::field::Empty,
        outcome = tracing::field::Empty,
        refusal = tracing::field::Empty,
        upstream_ms = tracing::field::Empty,
        response_bytes = tracing::field::Empty,
    );
    if proxy.run.span().span_context().is_valid() {
        let _ = span.set_parent(proxy.run.clone());
    }
    async move {
        let limits = &proxy.limits;
        let number = proxy
            .requests
            .fetch_add(1, Ordering::Relaxed)
            .saturating_add(1);
        tracing::Span::current().record("request_number", number);
        let Some(url) = request
            .headers()
            .get(TARGET_HEADER)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| Url::parse(value).ok())
        else {
            return refused(Refusal::InvalidUrl, limits);
        };
        if let Some(host) = url.host_str() {
            tracing::Span::current().record("host", host);
        }
        if let Some(destination) = destination(&url) {
            tracing::Span::current().record("destination", destination);
        }
        if number > limits.max_requests {
            return refused(Refusal::TooManyRequests, limits);
        }
        if proxy.response_bytes.load(Ordering::Relaxed) >= limits.max_total_response_bytes {
            return refused(Refusal::ResponseTooLarge, limits);
        }
        if let Err(refusal) = proxy.rules.url(&url) {
            return refused(refusal, limits);
        }
        // Resolve once here to say why a name is refused; the connection's
        // resolver checks again, and decides.
        if let Some(Host::Domain(name)) = url.host() {
            let port = url.port_or_known_default().unwrap_or(443);
            match proxy.resolver.resolve(name, port).await {
                Ok(addresses) => {
                    if let Err(refusal) = proxy.rules.addresses(&addresses) {
                        return refused(refusal, limits);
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
            .timeout(limits.request_timeout)
            .send()
            .await;
        let span = tracing::Span::current();
        span.record("upstream_ms", started.elapsed().as_millis() as u64);
        match answer {
            Ok(answer) => {
                span.record("status", answer.status().as_u16());
                let used = proxy.response_bytes.load(Ordering::Relaxed);
                let allowed = limits
                    .max_response_bytes
                    .min(limits.max_total_response_bytes.saturating_sub(used));
                // A declared length over the limit is refused before any of
                // it is read; an undeclared one is cut where it passes.
                if answer
                    .content_length()
                    .is_some_and(|length| length > allowed)
                {
                    return refused(Refusal::ResponseTooLarge, limits);
                }
                span.record("outcome", "forwarded");
                let mut response = Response::builder().status(answer.status());
                // A host can't make its answer read as the proxy's refusal.
                let mut headers = super::egress::end_to_end(answer.headers());
                headers.remove(REFUSED_HEADER);
                headers.remove(FAILED_HEADER);
                for (name, value) in &headers {
                    response = response.header(name, value);
                }
                let body = bounded_body(answer, limits, proxy.response_bytes.clone(), span.clone());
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
                    return refused(Refusal::PrivateAddress, limits);
                }
                failed(if error.is_timeout() {
                    "timed_out"
                } else {
                    "upstream_error"
                })
            }
        }
    }
    .instrument(span)
    .await
}

/// `answer`'s body, counted into the run's `total` as it streams: it ends
/// in an error once it passes the per-response or the run's byte limit, and
/// records how many bytes it carried on its request's `span` when it ends.
fn bounded_body(
    answer: reqwest::Response,
    limits: &ModuleEgressLimits,
    total: Arc<AtomicU64>,
    span: tracing::Span,
) -> impl futures::Stream<Item = std::io::Result<axum::body::Bytes>> + Send + 'static {
    struct Counted {
        bytes: u64,
        span: tracing::Span,
    }
    impl Drop for Counted {
        fn drop(&mut self) {
            self.span.record("response_bytes", self.bytes);
        }
    }
    let limits = *limits;
    let mut counted = Counted { bytes: 0, span };
    let mut over = false;
    answer.bytes_stream().map(move |chunk| {
        if over {
            return Err(std::io::Error::other("the response passed its byte limit"));
        }
        let chunk = chunk.map_err(std::io::Error::other)?;
        let size = chunk.len() as u64;
        counted.bytes += size;
        let run_total = total
            .fetch_add(size, Ordering::Relaxed)
            .saturating_add(size);
        if counted.bytes > limits.max_response_bytes || run_total > limits.max_total_response_bytes
        {
            over = true;
            counted
                .span
                .record("outcome", Refusal::ResponseTooLarge.label());
            counted
                .span
                .record("refusal", Refusal::ResponseTooLarge.label());
            return Err(std::io::Error::other(
                Refusal::ResponseTooLarge.message(&limits),
            ));
        }
        Ok(chunk)
    })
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
