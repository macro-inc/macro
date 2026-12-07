use super::*;
use axum::{Router, http::StatusCode, response::IntoResponse, routing::get};
use http_body_util::Empty;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn get_request(url: &str) -> ProxyRequest {
    http::Request::get(url)
        .body(Empty::new().map_err(|never| match never {}).boxed_unsync())
        .unwrap()
}

/// Serve on loopback: `/` counts hits, `/away` redirects to `/`.
async fn serve(hits: Arc<AtomicUsize>) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let router = Router::new()
        .route(
            "/",
            get(move || {
                hits.fetch_add(1, Ordering::SeqCst);
                async { "reached" }
            }),
        )
        .route(
            "/away",
            get(|| async { (StatusCode::TEMPORARY_REDIRECT, [("location", "/")]).into_response() }),
        );
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    port
}

#[tokio::test]
async fn internal_upstreams_are_refused_outside_local_development() {
    let hits = Arc::new(AtomicUsize::new(0));
    let port = serve(Arc::clone(&hits)).await;
    let forwarder = ReqwestForwarder::new(AddressPolicy::PublicOnly).unwrap();

    // Nothing listens there, so only the policy message tells a refusal
    // apart from a failed connect.
    let error = forwarder
        .forward(get_request("https://10.0.0.1/"))
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("not a public address"),
        "{error}"
    );

    for url in [
        format!("http://127.0.0.1:{port}/"),
        format!("http://localhost:{port}/"),
    ] {
        assert!(forwarder.forward(get_request(&url)).await.is_err(), "{url}");
    }
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn redirects_go_back_to_the_caller() {
    let hits = Arc::new(AtomicUsize::new(0));
    let port = serve(Arc::clone(&hits)).await;
    let forwarder = ReqwestForwarder::new(AddressPolicy::AnyAddress).unwrap();

    let response = forwarder
        .forward(get_request(&format!("http://localhost:{port}/away")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(hits.load(Ordering::SeqCst), 0);

    let response = forwarder
        .forward(get_request(&format!("http://localhost:{port}/")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

/// An upstream that does not answer says why, not only that sending failed:
/// reqwest's own message stops at "error sending request". The URL, which
/// its owner typed, is left out.
#[tokio::test]
async fn an_unanswered_upstream_names_its_cause() {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let forwarder = ReqwestForwarder::new(AddressPolicy::AnyAddress).unwrap();

    let error = forwarder
        .forward(get_request(&format!(
            "http://127.0.0.1:{port}/owner-path?key=owner-secret"
        )))
        .await
        .unwrap_err();

    assert!(matches!(error, EgressError::Upstream(_)), "{error:?}");
    let message = error.to_string();
    assert!(message.contains("error sending request"), "{message}");
    assert!(
        message.contains("could not connect: connection refused"),
        "{message}"
    );
    assert!(
        !message.contains("os error"),
        "an I/O error is named by its kind, not its text: {message}"
    );
    assert!(
        !message.contains("owner-path"),
        "the URL is left out: {message}"
    );
    assert!(
        !message.contains("owner-secret"),
        "the URL is left out: {message}"
    );
}

/// A request the egress service marked for Macro's connector service.
fn trusted_request(url: &str) -> ProxyRequest {
    let mut request = get_request(url);
    request.extensions_mut().insert(TrustedServiceCall);
    request
}

/// A forwarder that only reaches public addresses, but knows the connector
/// service at `localhost:<port>` (in-network http, as on a local stack).
fn with_connector_service(port: u16) -> ReqwestForwarder {
    let service = TrustedService::new(
        url::Url::parse(&format!("http://localhost:{port}")).unwrap(),
        true,
    )
    .unwrap();
    ReqwestForwarder::new(AddressPolicy::PublicOnly)
        .unwrap()
        .with_trusted_service(service)
        .unwrap()
}

/// The connector service is reached on its private address when the call
/// is marked for it; the same URL unmarked (a user's server pointed at it)
/// is held to the public-address guard.
#[tokio::test]
async fn the_connector_service_is_reached_on_its_private_address_only_when_marked() {
    let hits = Arc::new(AtomicUsize::new(0));
    let port = serve(Arc::clone(&hits)).await;
    let forwarder = with_connector_service(port);
    let url = format!("http://localhost:{port}/");

    // Refused by the guarded resolver, which names no cause in the error.
    assert!(forwarder.forward(get_request(&url)).await.is_err());
    assert_eq!(hits.load(Ordering::SeqCst), 0);

    let response = forwarder.forward(trusted_request(&url)).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
}

/// A marked call goes nowhere but the service's exact origin: a lookalike
/// host, its address written out, another port or https are refused before
/// anything is sent, and a redirect is handed back, not followed.
#[tokio::test]
async fn a_marked_call_reaches_only_the_connector_services_origin() {
    let hits = Arc::new(AtomicUsize::new(0));
    let port = serve(Arc::clone(&hits)).await;
    let other_port = serve(Arc::clone(&hits)).await;
    let forwarder = with_connector_service(port);

    for url in [
        format!("http://localhost.localdomain:{port}/"),
        format!("http://evil-localhost:{port}/"),
        format!("http://127.0.0.1:{port}/"),
        format!("http://localhost:{other_port}/"),
        format!("https://localhost:{port}/"),
    ] {
        let error = forwarder.forward(trusted_request(&url)).await.unwrap_err();
        assert!(
            matches!(error, EgressError::InsecureUpstream(_)),
            "{url}: {error:?}"
        );
    }
    assert_eq!(hits.load(Ordering::SeqCst), 0);

    let response = forwarder
        .forward(trusted_request(&format!("http://localhost:{port}/away")))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

/// A forwarder without the connector service refuses a marked call rather
/// than send it through either client.
#[tokio::test]
async fn a_marked_call_is_refused_without_a_configured_service() {
    let hits = Arc::new(AtomicUsize::new(0));
    let port = serve(Arc::clone(&hits)).await;
    let forwarder = ReqwestForwarder::new(AddressPolicy::AnyAddress).unwrap();

    let error = forwarder
        .forward(trusted_request(&format!("http://localhost:{port}/")))
        .await
        .unwrap_err();
    assert!(
        matches!(error, EgressError::InsecureUpstream(_)),
        "{error:?}"
    );
    assert_eq!(hits.load(Ordering::SeqCst), 0);
}

/// The connector service is https outside a local stack: an http URL is
/// refused at configuration.
#[test]
fn the_connector_service_is_https_outside_local() {
    let http = url::Url::parse("http://connector-service:8080").unwrap();
    assert!(matches!(
        TrustedService::new(http.clone(), false),
        Err(EgressError::InsecureUpstream(_))
    ));
    assert!(TrustedService::new(http, true).is_ok());
    assert!(
        TrustedService::new(
            url::Url::parse("https://connector.internal.example").unwrap(),
            false
        )
        .is_ok()
    );
}

/// A call to Macro's connector service carries this trace's context, so its
/// proxy span joins the caller's trace; a third party's call is given none.
#[tokio::test]
async fn a_marked_call_carries_the_callers_trace_context() {
    use opentelemetry::trace::{TraceContextExt as _, TracerProvider as _};
    use tracing::Instrument as _;
    use tracing_opentelemetry::OpenTelemetrySpanExt as _;
    use tracing_subscriber::layer::SubscriberExt as _;

    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    let _subscriber = tracing::subscriber::set_default(subscriber);
    tracing::callsite::rebuild_interest_cache();

    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recorded = Arc::clone(&seen);
    let router = Router::new().route(
        "/",
        get(move |headers: http::HeaderMap| async move {
            recorded.lock().unwrap().push(
                headers
                    .get("traceparent")
                    .and_then(|value| value.to_str().ok())
                    .map(str::to_owned),
            );
            "reached"
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let forwarder = with_connector_service(port);
    let local = ReqwestForwarder::new(AddressPolicy::AnyAddress).unwrap();
    let url = format!("http://localhost:{port}/");

    let span = tracing::info_span!("caller");
    let trace_id = span.context().span().span_context().trace_id().to_string();
    async {
        forwarder.forward(trusted_request(&url)).await.unwrap();
        local.forward(get_request(&url)).await.unwrap();
    }
    .instrument(span)
    .await;

    let seen = seen.lock().unwrap().clone();
    let trusted = seen[0].as_deref().expect("the connector service is traced");
    assert!(trusted.contains(&trace_id), "{trusted} in {trace_id}");
    assert_eq!(seen[1], None, "a third party gets no trace context");
}
