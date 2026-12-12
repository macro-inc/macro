//! A module's only way out: a proxy, one per run. The module's
//! worker may connect only to this listener (its `net` permission names
//! nothing else), and its `fetch` sends each request here with the URL it
//! wants in [`TARGET_HEADER`]. The proxy refuses Macro's hosts (by name, and
//! by the addresses those names resolve to), cloud load balancers and CDN
//! distributions named by their provider's host name (such a name reaches
//! whoever's it is, Macro's included), a name whose DNS answer passes
//! through a Macro host or a name Macro's hosts lead through (their load
//! balancers' and distributions'), private and other non-public addresses (after
//! resolving the name, and again in the resolver the connection uses, so a
//! name can't answer public once and private the next time), IP-literal
//! URLs (a module names the host it wants), and URLs with credentials. Each
//! new connection's peer address is checked again before a request goes on
//! it. It follows no redirects: the worker's `fetch` follows them itself,
//! sending each hop back through here. A run's module makes a bounded number
//! of requests, each bounded in time, and reads a bounded number of response
//! bytes, per response and in all.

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
use hickory_resolver::TokioResolver;
use hickory_resolver::proto::rr::RData;
use hickory_resolver::proto::rr::rdata::CNAME;
use hyper_util::client::legacy::connect::{Connection, HttpInfo};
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

/// How long what Macro's hosts resolve to is kept.
const MACRO_ADDRESSES_TTL: Duration = Duration::from_secs(5 * 60);
/// How long a Macro host that resolved to nothing is left before trying
/// again.
const MACRO_UNRESOLVED_TTL: Duration = Duration::from_secs(30);
/// Longest wait for one of Macro's hosts to resolve.
const RESOLVE_TIMEOUT: Duration = Duration::from_secs(2);
/// Longest wait for a module's host to resolve before its request is sent.
const MODULE_RESOLVE_TIMEOUT: Duration = Duration::from_secs(5);

/// Domains whose names are cloud load balancers' and CDN distributions'
/// own: each reaches whoever's balancer or distribution it is, and nothing
/// in the name says whose. Elastic Load Balancing names are matched apart
/// ([`is_provider_host`]), since the region sits on either side of `elb`.
const PROVIDER_DOMAINS: [&str; 2] = ["cloudfront.net", "awsglobalaccelerator.com"];
/// The AWS domains an Elastic Load Balancing name ends in.
const AWS_DOMAINS: [&str; 2] = ["amazonaws.com", "amazonaws.com.cn"];
/// Longest alias chain the test resolver follows.
#[cfg(test)]
const MAX_TEST_ALIASES: usize = 8;

/// What a name resolved to: its addresses, and every name its answer
/// passed through (the name itself and each alias on the way).
#[derive(Default)]
struct Resolution {
    addresses: Vec<SocketAddr>,
    names: Vec<String>,
}

/// Resolves a name and port to socket addresses.
type ResolveFn =
    dyn Fn(String, u16) -> BoxFuture<'static, std::io::Result<Resolution>> + Send + Sync;

/// How the proxy resolves a module's host names: the system's DNS
/// configuration, or a fixed table in tests.
#[derive(Clone)]
struct NameResolver(Arc<ResolveFn>);

impl NameResolver {
    /// A resolver from the system's DNS configuration that keeps the
    /// aliases an answer passes through. Without one every module request
    /// fails to resolve.
    fn system() -> Self {
        let built = TokioResolver::builder_tokio().and_then(|mut builder| {
            builder.options_mut().preserve_intermediates = true;
            builder.build()
        });
        match built {
            Ok(resolver) => {
                let resolver = Arc::new(resolver);
                Self(Arc::new(move |name, port| {
                    let resolver = resolver.clone();
                    Box::pin(async move { lookup(&resolver, &name, port).await })
                }))
            }
            Err(error) => {
                tracing::error!(error = %error, "could not set up DNS for module requests; each will fail");
                Self(Arc::new(|_, _| {
                    Box::pin(async {
                        Err(std::io::Error::other("no DNS resolver for module requests"))
                    })
                }))
            }
        }
    }

    async fn resolve(&self, name: &str, port: u16) -> std::io::Result<Resolution> {
        (self.0)(name.to_owned(), port).await
    }
}

/// `name`'s addresses, and every name in the answer: each record's owner
/// and each alias's target.
async fn lookup(resolver: &TokioResolver, name: &str, port: u16) -> std::io::Result<Resolution> {
    // Fully qualified, so no search domain turns a module's name into an
    // internal one.
    let fully_qualified = format!("{}.", name.trim_end_matches('.'));
    let found = resolver
        .lookup_ip(fully_qualified)
        .await
        .map_err(std::io::Error::other)?;
    let addresses = found
        .iter()
        .map(|address| SocketAddr::new(address, port))
        .collect();
    let names = std::iter::once(name.to_owned())
        .chain(found.as_lookup().answers().iter().flat_map(|record| {
            let alias = match &record.data {
                RData::CNAME(CNAME(target)) => Some(target.to_ascii()),
                _ => None,
            };
            std::iter::once(record.name.to_ascii()).chain(alias)
        }))
        // Synthesized answers (`localhost`) are owned by the root.
        .filter(|name| normalized(name).is_some())
        .collect();
    Ok(Resolution { addresses, names })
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

impl From<&code_execution_environment_core::ModuleLimits> for ModuleEgressLimits {
    fn from(limits: &code_execution_environment_core::ModuleLimits) -> Self {
        Self {
            max_requests: limits.max_requests,
            max_response_bytes: limits.max_response_bytes,
            max_total_response_bytes: limits.max_total_response_bytes,
            request_timeout: limits.request_timeout,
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

    /// Resolve names from `table` (name to addresses) instead of DNS,
    /// following `aliases` (name to the name it is an alias of) first; a
    /// name not in either doesn't resolve.
    #[cfg(test)]
    pub(crate) fn resolving_from(
        mut self,
        table: HashMap<String, Vec<IpAddr>>,
        aliases: HashMap<String, String>,
    ) -> Self {
        let table = Arc::new(table);
        let aliases = Arc::new(aliases);
        self.resolver = NameResolver(Arc::new(move |name, port| {
            let mut names = vec![name];
            while let Some(target) = names.last().and_then(|name| aliases.get(name))
                && names.len() <= MAX_TEST_ALIASES
            {
                names.push(target.clone());
            }
            let found = names.last().and_then(|name| table.get(name)).cloned();
            Box::pin(async move {
                let addresses = found
                    .ok_or_else(|| std::io::Error::other("no such name"))?
                    .into_iter()
                    .map(|address| SocketAddr::new(address, port))
                    .collect();
                Ok(Resolution { addresses, names })
            })
        }));
        self
    }

    /// Every host of Macro's services, in development, production and the
    /// environment this runs in (overrides included), public addresses only.
    pub fn macro_hosts() -> Result<Self, service_urls::ServiceUrlVarErr> {
        use service_urls::{ServiceUrls, macro_env::Environment};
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

    /// Why `host` is refused by name, if it is: one of the blocked names or
    /// under one, or a provider's load balancer or CDN name.
    fn refuses_name(&self, host: &str) -> Option<Refusal> {
        let Some(host) = normalized(host) else {
            return Some(Refusal::InvalidUrl);
        };
        if self.is_macro_name(&host) {
            Some(Refusal::MacroHost)
        } else if is_provider_host(&host) {
            Some(Refusal::ProviderHost)
        } else {
            None
        }
    }
}

impl ModuleEgressPolicy {
    /// Whether normalized `host` is a blocked host or a name under one.
    fn is_macro_name(&self, host: &str) -> bool {
        self.blocked_hosts
            .iter()
            .any(|blocked| is_under(host, blocked))
    }
}

/// Whether normalized `host` is `domain` or a name under it.
fn is_under(host: &str, domain: &str) -> bool {
    host == domain
        || host
            .strip_suffix(domain)
            .is_some_and(|rest| rest.ends_with('.'))
}

/// Whether normalized `host` names a cloud load balancer or CDN
/// distribution by its provider's domain: CloudFront, Global Accelerator,
/// or Elastic Load Balancing (`<name>.<region>.elb.amazonaws.com`,
/// `<name>.elb.<region>.amazonaws.com`, and the `.com.cn` forms).
fn is_provider_host(host: &str) -> bool {
    PROVIDER_DOMAINS.iter().any(|domain| is_under(host, domain))
        || AWS_DOMAINS.iter().any(|aws| {
            host.strip_suffix(aws)
                .and_then(|rest| rest.strip_suffix('.'))
                .is_some_and(|rest| rest.split('.').any(|label| label == "elb"))
        })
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

/// What Macro's hosts resolve to, kept for a while per host so a run with a
/// module doesn't wait on DNS each time.
#[derive(Default)]
pub(crate) struct MacroAddresses {
    resolved: tokio::sync::Mutex<HashMap<String, (Instant, Resolution)>>,
}

/// Where Macro's hosts lead: the addresses they resolve to, and the load
/// balancer and CDN names their answers pass through (a shared hosting
/// name in their answers isn't Macro's alone, so it isn't kept).
#[derive(Default)]
struct MacroDestinations {
    addresses: HashSet<IpAddr>,
    names: HashSet<String>,
}

impl MacroAddresses {
    /// Where every host in `hosts` leads, resolved by `resolver` (or, for
    /// a host it can't resolve, such as a local single-label name, by the
    /// system's `getaddrinfo`). A host that doesn't resolve adds nothing:
    /// its name is still blocked.
    #[tracing::instrument(
        name = "code_execution.module_egress.macro_hosts",
        skip_all,
        fields(hosts = hosts.len(), looked_up = tracing::field::Empty, unresolved = tracing::field::Empty)
    )]
    async fn of(&self, hosts: &BTreeSet<String>, resolver: &NameResolver) -> MacroDestinations {
        let now = Instant::now();
        let stale: Vec<String> = {
            let resolved = self.resolved.lock().await;
            hosts
                .iter()
                .filter(|host| {
                    resolved.get(*host).is_none_or(|(at, resolution)| {
                        let ttl = if resolution.addresses.is_empty() {
                            MACRO_UNRESOLVED_TTL
                        } else {
                            MACRO_ADDRESSES_TTL
                        };
                        now.duration_since(*at) > ttl
                    })
                })
                .cloned()
                .collect()
        };
        let span = tracing::Span::current();
        span.record("looked_up", stale.len());
        let fresh = futures::future::join_all(stale.into_iter().map(|host| async move {
            let resolution = match host.parse::<IpAddr>() {
                Ok(address) => Resolution {
                    addresses: vec![SocketAddr::new(address, 0)],
                    names: Vec::new(),
                },
                Err(_) => {
                    tokio::time::timeout(RESOLVE_TIMEOUT, resolve_macro_host(resolver, &host))
                        .await
                        .unwrap_or_default()
                }
            };
            (host, resolution)
        }))
        .await;
        span.record(
            "unresolved",
            fresh
                .iter()
                .filter(|(_, resolution)| resolution.addresses.is_empty())
                .count(),
        );
        let mut resolved = self.resolved.lock().await;
        for (host, resolution) in fresh {
            resolved.insert(host, (now, resolution));
        }
        let mut destinations = MacroDestinations::default();
        for (_, resolution) in hosts.iter().filter_map(|host| resolved.get(host)) {
            destinations
                .addresses
                .extend(resolution.addresses.iter().map(SocketAddr::ip));
            destinations.names.extend(
                resolution
                    .names
                    .iter()
                    .filter_map(|name| normalized(name))
                    .filter(|name| is_provider_host(name)),
            );
        }
        destinations
    }
}

/// One of Macro's hosts resolved by `resolver`, falling back to the
/// system's `getaddrinfo` (search domains and all) when it finds nothing.
async fn resolve_macro_host(resolver: &NameResolver, host: &str) -> Resolution {
    match resolver.resolve(host, 0).await {
        Ok(resolution) if !resolution.addresses.is_empty() => resolution,
        _ => Resolution {
            addresses: tokio::net::lookup_host((host, 0))
                .await
                .map(Iterator::collect)
                .unwrap_or_default(),
            names: Vec::new(),
        },
    }
}

/// One run's rules: the policy plus the run's own SDK hosts, and where all
/// of them lead.
struct Rules {
    policy: ModuleEgressPolicy,
    macro_addresses: HashSet<IpAddr>,
    /// Load balancer and CDN names Macro's hosts' answers pass through.
    macro_names: HashSet<String>,
}

/// Why the proxy refused a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Refusal {
    MacroHost,
    ProviderHost,
    PrivateAddress,
    AddressLiteral,
    InvalidUrl,
    Port,
    TooManyRequests,
    ResponseTooLarge,
}

impl Refusal {
    fn label(self) -> &'static str {
        match self {
            Self::MacroHost => "macro_host",
            Self::ProviderHost => "provider_host",
            Self::PrivateAddress => "private_address",
            Self::AddressLiteral => "address_literal",
            Self::InvalidUrl => "invalid_url",
            Self::Port => "port",
            Self::TooManyRequests => "request_limit",
            Self::ResponseTooLarge => "response_too_large",
        }
    }

    fn message(self, limits: &ModuleEgressLimits) -> String {
        match self {
            Self::MacroHost => {
                "a module can't reach Macro: call the SDK from the program instead, and pass the module what it needs as data".to_owned()
            }
            Self::ProviderHost => {
                "a module can't reach a load balancer or CDN by its provider's host name (elb.amazonaws.com, cloudfront.net, awsglobalaccelerator.com): use the site's own domain".to_owned()
            }
            Self::PrivateAddress => {
                "a module reaches only the public internet, not private, loopback or link-local addresses".to_owned()
            }
            Self::AddressLiteral => {
                "a module must name the host it fetches: URLs with an IP address for a host are refused".to_owned()
            }
            Self::InvalidUrl => {
                "a module may fetch only http and https URLs without credentials in them".to_owned()
            }
            Self::Port => {
                "a module reaches the internet only on ports 80 and 443".to_owned()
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

    /// Refuse `url` by its scheme, credentials and host name, and any IP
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
            Some(Host::Ipv4(_) | Host::Ipv6(_)) => Err(Refusal::AddressLiteral),
            Some(Host::Domain(name)) => self.policy.refuses_name(name).map_or(Ok(()), Err),
        }?;
        // Deployed, the service's hosts reach the internet only on 80 and
        // 443 (their security group): refuse any other port now rather
        // than let the connection hang until the request times out.
        if matches!(self.policy.addresses, AddressPolicy::PublicOnly)
            && !matches!(url.port_or_known_default(), Some(80 | 443))
        {
            return Err(Refusal::Port);
        }
        Ok(())
    }

    /// Refuse an answer that passed through a Macro host or a name one of
    /// Macro's hosts leads through, or holds a refused address. Other
    /// load balancer and CDN names are fine here: plenty of sites alias
    /// one, and a balancer or distribution reached by an alias sees the
    /// alias's host, not its own name. (The URL's own host was checked by
    /// [`Self::url`].)
    fn resolution(&self, resolution: &Resolution) -> Result<(), Refusal> {
        if resolution
            .names
            .iter()
            .filter_map(|name| normalized(name))
            .any(|name| self.policy.is_macro_name(&name) || self.macro_names.contains(&name))
        {
            return Err(Refusal::MacroHost);
        }
        resolution
            .addresses
            .iter()
            .try_for_each(|address| self.address(address.ip()))
    }
}

/// A connection refused because of where it went, and why.
#[derive(Debug, thiserror::Error)]
#[error("the module's request went to a refused host or address")]
struct RefusedDestination(Refusal);

/// A connection whose peer address its connector didn't report, so it
/// can't be checked: refused, as a failure rather than a refusal.
#[derive(Debug, thiserror::Error)]
#[error("the module's connection didn't report its peer address")]
struct UnknownPeer;

/// The error reqwest's `Resolve` and connector-layer traits require; the
/// errors put in it are [`RefusedDestination`] and [`UnknownPeer`], found
/// again by downcasting in [`forward`].
type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// The connection's resolver: an answer with any refused name or address
/// is refused whole, so what the proxy connects to is what it checked.
struct GuardedResolver {
    rules: Arc<Rules>,
    resolver: NameResolver,
}

impl Resolve for GuardedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let rules = self.rules.clone();
        let resolver = self.resolver.clone();
        Box::pin(async move {
            // reqwest replaces the port with the URL's before connecting.
            let resolution = resolver.resolve(name.as_str(), 0).await?;
            rules
                .resolution(&resolution)
                .map_err(|refusal| Box::new(RefusedDestination(refusal)) as BoxError)?;
            Ok(Box::new(resolution.addresses.into_iter()) as Addrs)
        })
    }
}

/// Checks the address each new connection reached before a request is
/// sent on it, whatever resolved it.
#[derive(Clone)]
struct PeerCheckLayer {
    rules: Arc<Rules>,
}

impl<S> tower::Layer<S> for PeerCheckLayer {
    type Service = PeerCheck<S>;

    fn layer(&self, inner: S) -> Self::Service {
        PeerCheck {
            inner,
            rules: self.rules.clone(),
        }
    }
}

/// A connector that refuses a connection whose peer the rules refuse, or
/// whose peer it can't tell.
#[derive(Clone)]
struct PeerCheck<S> {
    inner: S,
    rules: Arc<Rules>,
}

impl<S, Target> tower::Service<Target> for PeerCheck<S>
where
    S: tower::Service<Target>,
    S::Response: Connection + Send + 'static,
    S::Error: Into<BoxError>,
    S::Future: Send + 'static,
{
    type Response = S::Response;
    type Error = BoxError;
    type Future = BoxFuture<'static, Result<S::Response, BoxError>>;

    fn poll_ready(
        &mut self,
        context: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), BoxError>> {
        self.inner.poll_ready(context).map_err(Into::into)
    }

    fn call(&mut self, target: Target) -> Self::Future {
        let rules = self.rules.clone();
        let connecting = self.inner.call(target);
        Box::pin(async move {
            let connection = connecting.await.map_err(Into::into)?;
            let mut extras = axum::http::Extensions::new();
            connection.connected().get_extras(&mut extras);
            let peer = extras.get::<HttpInfo>().map(|info| info.remote_addr().ip());
            let peer = peer.ok_or_else(|| Box::new(UnknownPeer) as BoxError)?;
            rules
                .address(peer)
                .map_err(|refusal| Box::new(RefusedDestination(refusal)) as BoxError)?;
            Ok(connection)
        })
    }
}

/// One run's module proxy, listening until it is stopped or dropped.
pub(crate) struct ModuleEgress {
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
    /// Serve `listener`, refusing `policy`'s hosts and the run's own
    /// `sdk_hosts` (base URLs), and what they resolve to. Each request's
    /// span is a child of `run`, the run's trace context.
    pub(crate) async fn start(
        listener: super::launch::EgressListener,
        policy: &ModuleEgressPolicy,
        resolved: &MacroAddresses,
        sdk_hosts: impl IntoIterator<Item = &str>,
        run: opentelemetry::Context,
        limits: ModuleEgressLimits,
    ) -> std::io::Result<Self> {
        let mut policy = policy.clone();
        policy.blocked_hosts.extend(
            sdk_hosts
                .into_iter()
                .filter_map(|base| Url::parse(base).ok()?.host_str().and_then(normalized)),
        );
        let resolver = policy.resolver.clone();
        let macro_destinations = resolved.of(&policy.blocked_hosts, &resolver).await;
        let rules = Arc::new(Rules {
            policy,
            macro_addresses: macro_destinations.addresses,
            macro_names: macro_destinations.names,
        });
        // One client per run, since its resolver holds the run's rules. Each
        // request's own timeout bounds it, its body included.
        let client = reqwest::Client::builder()
            .dns_resolver(Arc::new(GuardedResolver {
                rules: rules.clone(),
                resolver: resolver.clone(),
            }))
            .connector_layer(PeerCheckLayer {
                rules: rules.clone(),
            })
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(std::io::Error::other)?;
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
        Ok(Self {
            task: Some(super::egress::serve(listener, app)),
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
            let resolve_span = tracing::info_span!(
                "code_execution.module_egress.resolve",
                addresses = tracing::field::Empty,
                aliases = tracing::field::Empty,
                outcome = tracing::field::Empty,
            );
            let resolving = proxy
                .resolver
                .resolve(name, port)
                .instrument(resolve_span.clone());
            let outcome = match tokio::time::timeout(MODULE_RESOLVE_TIMEOUT, resolving).await {
                Ok(Ok(resolution)) => {
                    resolve_span.record("addresses", resolution.addresses.len());
                    resolve_span.record("aliases", resolution.names.len().saturating_sub(1));
                    proxy.rules.resolution(&resolution).map_err(Ok)
                }
                Ok(Err(_)) => Err(Err("did_not_resolve")),
                Err(_) => Err(Err("resolve_timed_out")),
            };
            resolve_span.record(
                "outcome",
                match &outcome {
                    Ok(()) => "resolved",
                    Err(Ok(refusal)) => refusal.label(),
                    Err(Err(failure)) => failure,
                },
            );
            match outcome {
                Ok(()) => {}
                Err(Ok(refusal)) => return refused(refusal, limits),
                Err(Err(failure)) => return failed(failure),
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
                let causes = || {
                    std::error::Error::source(&error)
                        .into_iter()
                        .flat_map(|source| std::iter::successors(Some(source), |e| e.source()))
                };
                if causes().any(|source| source.is::<UnknownPeer>()) {
                    return failed("unknown_peer");
                }
                let refusal = causes()
                    .find_map(|source| source.downcast_ref::<RefusedDestination>())
                    .map(|refused| refused.0);
                if let Some(refusal) = refusal {
                    // It passed when checked, then answered or connected
                    // somewhere else.
                    return refused(refusal, limits);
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
