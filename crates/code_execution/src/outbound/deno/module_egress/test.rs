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

/// An IP literal is judged directly: private and Macro's addresses are
/// refused; so is any scheme but http(s) and a URL with credentials.
#[test]
fn literals_schemes_and_credentials_are_checked() {
    let rules = rules(&[], &["52.44.223.116"]);
    assert_eq!(
        check(&rules, "http://52.44.223.116/"),
        Err(Refusal::MacroHost)
    );
    for private in [
        "http://127.0.0.1:8080/",
        "http://10.0.0.2/",
        "http://169.254.169.254/latest/meta-data",
        "http://[::1]/",
        "http://[::ffff:10.0.0.1]/",
        "http://0.0.0.0/",
    ] {
        assert_eq!(
            check(&rules, private),
            Err(Refusal::PrivateAddress),
            "{private}"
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
    assert_eq!(check(&rules, "https://1.1.1.1/"), Ok(()));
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
        assert!(policy.blocks_name(host), "{host}");
    }
    assert!(!policy.blocks_name("example.org"));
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

/// A proxy for `policy` under `limits`, and a client that sends it requests.
async fn proxy(
    policy: ModuleEgressPolicy,
    limits: ModuleEgressLimits,
) -> (ModuleEgress, reqwest::Client) {
    let egress = ModuleEgress::start(
        &policy,
        &MacroAddresses::default(),
        std::iter::empty(),
        &std::collections::BTreeMap::new(),
        limits,
    )
    .await
    .unwrap();
    (
        egress,
        reqwest::Client::builder().no_proxy().build().unwrap(),
    )
}

async fn send(egress: &ModuleEgress, client: &reqwest::Client, url: &str) -> reqwest::Response {
    client
        .get(format!("http://{}/", egress.address))
        .header(TARGET_HEADER, url)
        .send()
        .await
        .unwrap()
}

async fn refusal_of(egress: &ModuleEgress, client: &reqwest::Client, url: &str) -> Option<String> {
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
/// refused through the proxy whether a module names them by IP literal or
/// by a name that resolves there (alone or among public addresses), and
/// the refusal and destination are on the request's span.
#[tokio::test]
async fn metadata_addresses_are_refused_by_literal_and_by_name() {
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
    let policy =
        ModuleEgressPolicy::new(Vec::new(), AddressPolicy::PublicOnly).resolving_from(names);
    let (egress, client) = proxy(policy, TEST_LIMITS).await;
    for url in [
        "http://169.254.169.254/latest/meta-data/iam/security-credentials/",
        "http://169.254.170.2/v2/credentials",
        "http://169.254.169.123/",
        "http://[fd00:ec2::254]/latest/meta-data",
        "http://[fe80::a9fe:a9fe]/",
        "http://[::ffff:169.254.169.254]/",
        "http://100.100.100.200/latest/meta-data",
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

/// A local upstream: `/big` answers `bytes` bytes with their length,
/// `/stream` the same without one, `/hang` never; anything else `ok`.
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
    let (port, _task) = super::super::egress::listen(app).await.unwrap();
    format!("http://127.0.0.1:{port}")
}

fn local_policy() -> ModuleEgressPolicy {
    ModuleEgressPolicy::new(Vec::new(), AddressPolicy::AnyAddress)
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
