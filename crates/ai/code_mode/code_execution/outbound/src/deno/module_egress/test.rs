use super::*;

fn rules(blocked: &[&str], macro_addresses: &[&str]) -> Rules {
    Rules {
        policy: ModuleEgressPolicy::new(
            blocked.iter().map(|host| (*host).to_owned()),
            AddressPolicy::PublicOnly,
        ),
        macro_addresses: macro_addresses
            .iter()
            .map(|address| address.parse().unwrap())
            .collect(),
        macro_names: HashSet::new(),
    }
}

fn check(rules: &Rules, url: &str) -> Result<(), Refusal> {
    rules.url(&Url::parse(url).unwrap())
}

/// A blocked host blocks itself and every name under it, however it is
/// written, but not a name that only ends with the same letters.
#[test]
fn a_blocked_host_blocks_its_subdomains_only() {
    let rules = rules(&["macro.com", "Gateway.Example.org."], &[]);
    for refused in [
        "https://macro.com/",
        "https://MACRO.com./x",
        "https://dev-gateway.macro.com/dss",
        "http://a.b.macro.com:8080/",
        "https://gateway.example.org/",
    ] {
        assert_eq!(check(&rules, refused), Err(Refusal::MacroHost), "{refused}");
    }
    for allowed in [
        "https://notmacro.com/",
        "https://macro.com.evil.net/",
        "https://example.org/",
    ] {
        assert_eq!(check(&rules, allowed), Ok(()), "{allowed}");
    }
}

/// An IP literal is refused whatever address it names: a module names the
/// host it fetches. So is any scheme but http(s) and a URL with credentials.
#[test]
fn literals_schemes_and_credentials_are_refused() {
    let rules = rules(&[], &[]);
    for literal in [
        "https://1.1.1.1/",
        "http://127.0.0.1:8080/",
        "http://169.254.169.254/latest/meta-data",
        "http://[::1]/",
        "http://[2606:4700::1111]/",
        "http://2130706433/",
        "http://0x7f.1/",
    ] {
        assert_eq!(
            check(&rules, literal),
            Err(Refusal::AddressLiteral),
            "{literal}"
        );
    }
    for invalid in [
        "ftp://example.org/",
        "https://user:pw@example.org/",
        "file:///etc/passwd",
    ] {
        assert_eq!(
            check(&rules, invalid),
            Err(Refusal::InvalidUrl),
            "{invalid}"
        );
    }
}

/// A resolved or connected address is refused when it is one of Macro's
/// addresses or not public.
#[test]
fn macro_and_private_addresses_are_refused() {
    let rules = rules(&[], &["52.44.223.116"]);
    let address = |text: &str| rules.address(text.parse().unwrap());
    assert_eq!(address("52.44.223.116"), Err(Refusal::MacroHost));
    for private in [
        "127.0.0.1",
        "10.0.0.2",
        "169.254.169.254",
        "::1",
        "::ffff:10.0.0.1",
        "0.0.0.0",
    ] {
        assert_eq!(address(private), Err(Refusal::PrivateAddress), "{private}");
    }
    assert_eq!(address("1.1.1.1"), Ok(()));
}

/// A load balancer or CDN distribution named by its provider's domain is
/// refused, whoever's it is, in every form the provider gives; a name that
/// only looks like one is not.
#[test]
fn provider_load_balancer_and_cdn_names_are_refused() {
    let rules = rules(&[], &[]);
    for refused in [
        "https://my-alb-1234567890.us-east-1.elb.amazonaws.com/",
        "https://dualstack.my-alb-1234567890.us-east-1.elb.amazonaws.com/",
        "https://my-nlb-0123456789abcdef.elb.us-west-2.amazonaws.com/",
        "https://internal-api-123.eu-west-1.ELB.amazonaws.com./x",
        "https://my-lb-123.cn-north-1.elb.amazonaws.com.cn/",
        "https://d1234abcd.cloudfront.net/index.html",
        "https://a1234.awsglobalaccelerator.com/",
    ] {
        assert_eq!(
            check(&rules, refused),
            Err(Refusal::ProviderHost),
            "{refused}"
        );
    }
    for allowed in [
        "https://elb.example.com/",
        "https://notcloudfront.net/",
        "https://cloudfront.net.example.org/",
        "https://my-bucket.s3.amazonaws.com/file",
        "https://elbow.us-east-1.amazonaws.com/",
    ] {
        assert_eq!(check(&rules, allowed), Ok(()), "{allowed}");
    }
}

/// Macro's hosts come from `macro_service_urls`, so every service host in
/// development and production is blocked without listing it here.
#[test]
fn macro_hosts_cover_every_environment() {
    let policy = ModuleEgressPolicy::macro_hosts().unwrap();
    for host in [
        "macro.com",
        "dev.macro.com",
        "gateway.macro.com",
        "dev-gateway.macro.com",
        "static-file-service.macro.com",
    ] {
        assert_eq!(
            policy.refuses_name(host),
            Some(Refusal::MacroHost),
            "{host}"
        );
    }
    assert_eq!(policy.refuses_name("example.org"), None);
    assert_eq!(policy.addresses, AddressPolicy::PublicOnly);
}

/// A request span's destination is its scheme, host and port: never its
/// path, query or credentials, which may hold secrets.
#[test]
fn a_destination_leaves_out_path_query_and_credentials() {
    for (url, expected) in [
        (
            "https://user:pw@example.org/v1/items?token=secret#x",
            "https://example.org:443",
        ),
        ("http://example.org:8080/", "http://example.org:8080"),
        (
            "http://169.254.169.254/latest/meta-data/iam",
            "http://169.254.169.254:80",
        ),
        (
            "https://[2606:4700::1111]/dns-query?name=x",
            "https://[2606:4700::1111]:443",
        ),
    ] {
        assert_eq!(
            destination(&Url::parse(url).unwrap()).as_deref(),
            Some(expected),
            "{url}"
        );
    }
}

const TEST_LIMITS: ModuleEgressLimits = ModuleEgressLimits {
    max_requests: 50,
    max_response_bytes: 1024 * 1024,
    max_total_response_bytes: 4 * 1024 * 1024,
    request_timeout: Duration::from_secs(10),
};

/// Every module request span's fields, in order, as text.
#[derive(Clone, Default)]
struct Spans(Arc<std::sync::Mutex<Vec<(tracing::span::Id, SpanFields)>>>);

type SpanFields = HashMap<String, String>;

struct FieldText<'a>(&'a mut HashMap<String, String>);

impl tracing::field::Visit for FieldText<'_> {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.0.insert(field.name().to_owned(), value.to_owned());
    }

    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.insert(field.name().to_owned(), format!("{value:?}"));
    }
}

impl<S> tracing_subscriber::Layer<S> for Spans
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        id: &tracing::span::Id,
        _: tracing_subscriber::layer::Context<'_, S>,
    ) {
        if attrs.metadata().name() != "code_execution.module_egress" {
            return;
        }
        let mut fields = HashMap::new();
        attrs.record(&mut FieldText(&mut fields));
        self.0.lock().unwrap().push((id.clone(), fields));
    }

    fn on_record(
        &self,
        id: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        _: tracing_subscriber::layer::Context<'_, S>,
    ) {
        if let Some((_, fields)) = self
            .0
            .lock()
            .unwrap()
            .iter_mut()
            // The registry reuses a closed span's id: the latest is this one.
            .rev()
            .find(|(seen, _)| seen == id)
        {
            values.record(&mut FieldText(fields));
        }
    }
}

impl Spans {
    fn all(&self) -> Vec<HashMap<String, String>> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .map(|(_, fields)| fields.clone())
            .collect()
    }
}

/// A fresh loopback listener and its address.
async fn loopback_listener() -> (String, super::super::launch::EgressListener) {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let address = listener.local_addr().unwrap().to_string();
    (address, super::super::launch::EgressListener::Tcp(listener))
}

/// A started proxy and the address it listens on.
struct Proxy {
    egress: ModuleEgress,
    address: String,
}

impl Proxy {
    async fn stop(self) {
        self.egress.stop().await;
    }
}

/// A proxy for `policy` under `limits`, and a client that sends it requests.
async fn proxy(policy: ModuleEgressPolicy, limits: ModuleEgressLimits) -> (Proxy, reqwest::Client) {
    let (address, listener) = loopback_listener().await;
    let egress = ModuleEgress::start(
        listener,
        &policy,
        &MacroAddresses::default(),
        std::iter::empty(),
        opentelemetry::Context::new(),
        limits,
    )
    .await
    .unwrap();
    (
        Proxy { egress, address },
        reqwest::Client::builder().no_proxy().build().unwrap(),
    )
}

async fn send(egress: &Proxy, client: &reqwest::Client, url: &str) -> reqwest::Response {
    client
        .get(format!("http://{}/", egress.address))
        .header(TARGET_HEADER, url)
        .send()
        .await
        .unwrap()
}

async fn refusal_of(egress: &Proxy, client: &reqwest::Client, url: &str) -> Option<String> {
    let response = send(egress, client, url).await;
    let refusal = response
        .headers()
        .get(REFUSED_HEADER)
        .map(|value| value.to_str().unwrap().to_owned());
    if refusal.is_some() {
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
    }
    refusal
}

/// Cloud metadata services and other link-local and private addresses are
/// refused through the proxy: by IP literal as a literal, and by a name
/// that resolves there (alone or among public addresses) as private; the
/// refusal and destination are on the request's span.
#[tokio::test]
async fn metadata_addresses_are_refused_by_literal_and_by_name() {
    // With one dispatcher registered, a callsite another test's thread hits
    // first takes that thread's (no-op) interest for good; a second live
    // dispatcher makes tracing ask every registered one, this test's too.
    let _second = tracing::Dispatch::new(tracing::subscriber::NoSubscriber::default());
    let spans = Spans::default();
    let _guard = tracing::subscriber::set_default(tracing_subscriber::layer::SubscriberExt::with(
        tracing_subscriber::registry(),
        spans.clone(),
    ));
    let address = |text: &str| text.parse::<IpAddr>().unwrap();
    let names = HashMap::from([
        ("metadata.test".to_owned(), vec![address("169.254.169.254")]),
        ("ecs.test".to_owned(), vec![address("169.254.170.2")]),
        ("v6.test".to_owned(), vec![address("fd00:ec2::254")]),
        ("alibaba.test".to_owned(), vec![address("100.100.100.200")]),
        (
            "mixed.test".to_owned(),
            vec![address("1.1.1.1"), address("169.254.169.254")],
        ),
        (
            "mapped.test".to_owned(),
            vec![address("::ffff:169.254.169.254")],
        ),
    ]);
    let policy = ModuleEgressPolicy::new(Vec::new(), AddressPolicy::PublicOnly)
        .resolving_from(names, HashMap::new());
    let (egress, client) = proxy(policy, TEST_LIMITS).await;
    for url in [
        "http://169.254.169.254/latest/meta-data/iam/security-credentials/",
        "http://169.254.170.2/v2/credentials",
        "http://169.254.169.123/",
        "http://[fd00:ec2::254]/latest/meta-data",
        "http://[fe80::a9fe:a9fe]/",
        "http://[::ffff:169.254.169.254]/",
        "http://100.100.100.200/latest/meta-data",
    ] {
        assert_eq!(
            refusal_of(&egress, &client, url).await.as_deref(),
            Some("address_literal"),
            "{url}"
        );
    }
    for url in [
        "http://metadata.test/computeMetadata/v1/",
        "http://ecs.test/v2/credentials",
        "http://v6.test/latest/meta-data",
        "http://alibaba.test/latest/meta-data",
        "http://mixed.test/",
        "http://mapped.test/",
    ] {
        assert_eq!(
            refusal_of(&egress, &client, url).await.as_deref(),
            Some("private_address"),
            "{url}"
        );
    }
    let recorded = spans.all();
    let metadata = recorded
        .iter()
        .find(|fields| fields.get("host").map(String::as_str) == Some("metadata.test"))
        .expect("the request's span");
    assert_eq!(metadata["destination"], "http://metadata.test:80");
    assert_eq!(metadata["refusal"], "private_address");
    assert!(
        recorded.iter().all(|fields| !fields
            .values()
            .any(|value| value.contains("security-credentials"))),
        "a span holds a path: {recorded:?}"
    );
    egress.stop().await;
}

/// The name the local upstream is reached by: a module can't use its IP.
const UPSTREAM: &str = "upstream.test";

/// A local upstream: `/big` answers `bytes` bytes with their length,
/// `/stream` the same without one, `/hang` never; anything else `ok`. Its
/// base URL names it [`UPSTREAM`].
async fn upstream(bytes: usize) -> String {
    use axum::routing::get;
    let app = axum::Router::new()
        .route("/big", get(move || async move { "x".repeat(bytes) }))
        .route(
            "/stream",
            get(move || async move {
                let chunks =
                    futures::stream::iter((0..bytes.div_ceil(512)).map(|_| {
                        Ok::<_, std::io::Error>(axum::body::Bytes::from(vec![b'x'; 512]))
                    }));
                Body::from_stream(chunks)
            }),
        )
        .route("/hang", get(std::future::pending::<&'static str>))
        .fallback(|| async { "ok" });
    let (address, listener) = loopback_listener().await;
    let _task = super::super::egress::serve(listener, app);
    let port = address.rsplit_once(':').unwrap().1;
    format!("http://{UPSTREAM}:{port}")
}

fn loopback() -> Vec<IpAddr> {
    vec![IpAddr::from([127, 0, 0, 1])]
}

/// Any address, with [`UPSTREAM`] resolving to loopback.
fn local_policy() -> ModuleEgressPolicy {
    ModuleEgressPolicy::new(Vec::new(), AddressPolicy::AnyAddress).resolving_from(
        HashMap::from([(UPSTREAM.to_owned(), loopback())]),
        HashMap::new(),
    )
}

/// A module's requests are counted per run; past the limit each is refused.
#[tokio::test]
async fn a_run_makes_a_bounded_number_of_requests() {
    let host = upstream(10).await;
    let (egress, client) = proxy(
        local_policy(),
        ModuleEgressLimits {
            max_requests: 2,
            ..TEST_LIMITS
        },
    )
    .await;
    for _ in 0..2 {
        let response = send(&egress, &client, &format!("{host}/")).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.text().await.unwrap(), "ok");
    }
    let response = send(&egress, &client, &format!("{host}/")).await;
    assert_eq!(response.headers()[REFUSED_HEADER], "request_limit");
    assert!(
        response
            .text()
            .await
            .unwrap()
            .contains("at most 2 requests")
    );
    egress.stop().await;
}

/// One response may carry only so many bytes: a declared length over it
/// is refused unread, an undeclared one is cut where it passes.
#[tokio::test]
async fn a_response_is_bounded() {
    let host = upstream(4096).await;
    let limits = ModuleEgressLimits {
        max_response_bytes: 1024,
        ..TEST_LIMITS
    };
    let (egress, client) = proxy(local_policy(), limits).await;
    assert_eq!(
        refusal_of(&egress, &client, &format!("{host}/big"))
            .await
            .as_deref(),
        Some("response_too_large")
    );
    let streamed = send(&egress, &client, &format!("{host}/stream")).await;
    assert_eq!(streamed.status(), StatusCode::OK);
    assert!(
        streamed.bytes().await.is_err(),
        "an oversized body ends in an error"
    );
    egress.stop().await;
}

/// The run's responses together may carry only so many bytes.
#[tokio::test]
async fn a_runs_responses_are_bounded_together() {
    let host = upstream(2000).await;
    let limits = ModuleEgressLimits {
        max_response_bytes: 2048,
        max_total_response_bytes: 3000,
        ..TEST_LIMITS
    };
    let (egress, client) = proxy(local_policy(), limits).await;
    let first = send(&egress, &client, &format!("{host}/big")).await;
    assert_eq!(first.bytes().await.unwrap().len(), 2000);
    assert_eq!(
        refusal_of(&egress, &client, &format!("{host}/big"))
            .await
            .as_deref(),
        Some("response_too_large")
    );
    egress.stop().await;
}

/// A request that takes longer than its timeout fails like an unanswered one.
#[tokio::test]
async fn a_request_is_bounded_in_time() {
    let host = upstream(0).await;
    let limits = ModuleEgressLimits {
        request_timeout: Duration::from_secs(1),
        ..TEST_LIMITS
    };
    let (egress, client) = proxy(local_policy(), limits).await;
    let response = send(&egress, &client, &format!("{host}/hang")).await;
    assert_eq!(response.headers()[FAILED_HEADER], "timed_out");
    egress.stop().await;
}

/// A name aliasing a Macro host, or a load balancer or CDN name one of
/// Macro's hosts leads through, is refused as Macro; a site aliasing some
/// other balancer or distribution is reached.
#[tokio::test]
async fn an_alias_of_a_macro_destination_is_refused() {
    let host = upstream(0).await;
    let port = host.rsplit(':').next().unwrap();
    let macro_alb = "macro-alb-123.us-east-1.elb.amazonaws.com";
    let macro_cdn = "dmacro.cloudfront.net";
    let policy = ModuleEgressPolicy::new(
        ["macro.test".to_owned(), "app.macro.test".to_owned()],
        AddressPolicy::AnyAddress,
    )
    .resolving_from(
        HashMap::from([
            (UPSTREAM.to_owned(), loopback()),
            (
                "api.macro.test".to_owned(),
                vec!["192.0.2.30".parse().unwrap()],
            ),
            (macro_alb.to_owned(), vec!["192.0.2.10".parse().unwrap()]),
            (macro_cdn.to_owned(), vec!["192.0.2.20".parse().unwrap()]),
            (
                "vendor-alb-9.us-east-1.elb.amazonaws.com".to_owned(),
                loopback(),
            ),
            ("dvendor.cloudfront.net".to_owned(), loopback()),
        ]),
        HashMap::from([
            ("macro.test".to_owned(), macro_alb.to_owned()),
            ("app.macro.test".to_owned(), macro_cdn.to_owned()),
            ("to-macro.example".to_owned(), "api.macro.test".to_owned()),
            ("to-alb.example".to_owned(), "hop.example".to_owned()),
            ("hop.example".to_owned(), macro_alb.to_owned()),
            ("to-cdn.example".to_owned(), macro_cdn.to_owned()),
            (
                "vendor-api.example".to_owned(),
                "vendor-alb-9.us-east-1.elb.amazonaws.com".to_owned(),
            ),
            (
                "vendor-cdn.example".to_owned(),
                "dvendor.cloudfront.net".to_owned(),
            ),
            ("to-upstream.example".to_owned(), UPSTREAM.to_owned()),
        ]),
    );
    let (egress, client) = proxy(policy, TEST_LIMITS).await;
    for name in ["to-macro.example", "to-alb.example", "to-cdn.example"] {
        assert_eq!(
            refusal_of(&egress, &client, &format!("http://{name}:{port}/"))
                .await
                .as_deref(),
            Some("macro_host"),
            "{name}"
        );
    }
    for name in [
        "vendor-api.example",
        "vendor-cdn.example",
        "to-upstream.example",
    ] {
        let response = send(&egress, &client, &format!("http://{name}:{port}/")).await;
        assert_eq!(response.status(), StatusCode::OK, "{name}");
        assert_eq!(response.text().await.unwrap(), "ok");
    }
    egress.stop().await;
}

/// A connector that connects to `address`, whatever it was asked for: a
/// stand-in for one that reached somewhere other than what resolved.
fn connecting_to(
    address: SocketAddr,
) -> impl tower::Service<
    (),
    Response = hyper_util::rt::TokioIo<tokio::net::TcpStream>,
    Error = std::io::Error,
    Future = BoxFuture<'static, std::io::Result<hyper_util::rt::TokioIo<tokio::net::TcpStream>>>,
> + Clone {
    tower::service_fn(move |()| {
        Box::pin(async move {
            Ok(hyper_util::rt::TokioIo::new(
                tokio::net::TcpStream::connect(address).await?,
            ))
        }) as BoxFuture<'static, _>
    })
}

async fn peer_refusal(rules: Rules, address: SocketAddr) -> Option<Refusal> {
    use tower::{Layer, ServiceExt};
    let connector = PeerCheckLayer {
        rules: Arc::new(rules),
    }
    .layer(connecting_to(address));
    match connector.oneshot(()).await {
        Ok(_) => None,
        Err(error) => Some(
            error
                .downcast_ref::<RefusedDestination>()
                .expect("a refusal, not a connection error")
                .0,
        ),
    }
}

/// Each connection's peer is checked once it connects, whatever resolved
/// it: a private peer or one of Macro's addresses is refused before any
/// request is sent on the connection, and an allowed one is kept.
#[tokio::test]
async fn a_connection_to_a_refused_peer_is_refused() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let accepting = tokio::spawn(async move {
        loop {
            if listener.accept().await.is_err() {
                break;
            }
        }
    });
    assert_eq!(
        peer_refusal(rules(&[], &[]), address).await,
        Some(Refusal::PrivateAddress)
    );
    let mut macro_peer = rules(&[], &["127.0.0.1"]);
    macro_peer.policy.addresses = AddressPolicy::AnyAddress;
    assert_eq!(
        peer_refusal(macro_peer, address).await,
        Some(Refusal::MacroHost)
    );
    let mut any = rules(&[], &[]);
    any.policy.addresses = AddressPolicy::AnyAddress;
    assert_eq!(peer_refusal(any, address).await, None);
    accepting.abort();
}

/// A connection that doesn't report where it went.
struct Unreported;

impl hyper_util::client::legacy::connect::Connection for Unreported {
    fn connected(&self) -> hyper_util::client::legacy::connect::Connected {
        hyper_util::client::legacy::connect::Connected::new()
    }
}

/// A connection whose peer the connector doesn't report fails closed, as
/// a failure rather than a refusal of some address.
#[tokio::test]
async fn a_connection_without_a_known_peer_fails() {
    use tower::{Layer, ServiceExt};
    let mut any = rules(&[], &[]);
    any.policy.addresses = AddressPolicy::AnyAddress;
    let connector = PeerCheckLayer {
        rules: Arc::new(any),
    }
    .layer(tower::service_fn(|()| async {
        Ok::<_, std::io::Error>(Unreported)
    }));
    let error = connector.oneshot(()).await.err().expect("refused");
    assert!(error.is::<UnknownPeer>(), "{error}");
}

/// The system resolver answers with the addresses and the names the answer
/// passed through, starting with the name asked for.
#[tokio::test]
async fn the_system_resolver_reports_the_names_it_passed_through() {
    let resolution = NameResolver::system()
        .resolve("localhost", 8080)
        .await
        .unwrap();
    assert!(
        resolution
            .addresses
            .iter()
            .all(|address| address.ip().is_loopback() && address.port() == 8080),
        "{:?}",
        resolution.addresses
    );
    assert!(!resolution.addresses.is_empty());
    assert_eq!(
        resolution.names.first().map(String::as_str),
        Some("localhost")
    );
    let mut local = rules(&[], &[]);
    local.policy.addresses = AddressPolicy::AnyAddress;
    assert_eq!(local.resolution(&resolution), Ok(()));
}

/// With public addresses only (as deployed, where the hosts reach the
/// internet on 80 and 443 alone), another port is refused at once instead
/// of hanging until the request times out.
#[tokio::test]
async fn a_public_only_module_is_refused_other_ports_at_once() {
    let policy = ModuleEgressPolicy::new(Vec::new(), AddressPolicy::PublicOnly);
    let (egress, client) = proxy(policy, TEST_LIMITS).await;
    for url in ["https://example.test:8443/", "http://example.test:8080/x"] {
        assert_eq!(
            refusal_of(&egress, &client, url).await.as_deref(),
            Some("port"),
            "{url}"
        );
    }
    egress.stop().await;
}
