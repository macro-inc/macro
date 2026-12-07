use std::collections::HashMap;
use std::convert::Infallible;
use std::io::Write;
use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use connector_core::model::Error;
use connector_core::ports::outbound::Transport;
use connector_testkit::contracts::{TransportEnv, transport as transport_contract};
use futures::StreamExt;
use futures::channel::mpsc;
use http::{HeaderMap, Method, StatusCode};
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Full, StreamBody};
use hyper::body::{Frame, Incoming};
use hyper_util::rt::TokioIo;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use url::Url;

use super::resolver::{PublicResolver, screen};
use super::{ReqwestTransport, TransportConfig, client_builder, is_internal_name};

/// The repository's local development CA and its certificate for
/// `localhost` and `*.localhost` (not secrets: infra/local/certs/README.md).
const CA: &[u8] = include_bytes!("../../../../../../infra/local/certs/ca.pem");
const CERTIFICATE: &[u8] = include_bytes!("../../../../../../infra/local/certs/localhost.pem");
const KEY: &[u8] = include_bytes!("../../../../../../infra/local/certs/localhost-key.pem");

/// The test server's name, which the test client resolves to the server.
/// The server presents the `localhost` certificate, so the test client
/// checks its chain but not its name.
const HOST: &str = "vendor.example.com";
const OK_BODY: &[u8] = b"hello from the vendor";
const GZIP_TEXT: &[u8] = b"compressible compressible compressible compressible";

type ServerBody = UnsyncBoxBody<Bytes, Infallible>;

/// What the server last received on `/echo`.
struct Seen {
    method: Method,
    headers: HeaderMap,
    body: Bytes,
}

#[derive(Default)]
struct State {
    requests: AtomicUsize,
    echoed: Mutex<Option<Seen>>,
    /// The body `/drip` streams, chunk by chunk as the test sends them.
    drip: Mutex<Option<mpsc::UnboundedReceiver<Bytes>>>,
}

/// An HTTPS/1.1 server on 127.0.0.1 with the development certificate.
struct Server {
    address: SocketAddr,
    state: Arc<State>,
}

impl Server {
    async fn start() -> Self {
        let certificates = CertificateDer::pem_slice_iter(CERTIFICATE)
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let key = PrivateKeyDer::from_pem_slice(KEY).unwrap();
        let mut config = rustls::ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::aws_lc_rs::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(certificates, key)
        .unwrap();
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let state = Arc::new(State::default());

        let accept_state = state.clone();
        tokio::spawn(async move {
            loop {
                let Ok((socket, _)) = listener.accept().await else {
                    return;
                };
                let acceptor = acceptor.clone();
                let state = accept_state.clone();
                tokio::spawn(async move {
                    let Ok(tls) = acceptor.accept(socket).await else {
                        return;
                    };
                    let service = hyper::service::service_fn(move |request| {
                        let state = state.clone();
                        async move { Ok::<_, Infallible>(answer(&state, request).await) }
                    });
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(TokioIo::new(tls), service)
                        .await;
                });
            }
        });

        Self { address, state }
    }

    fn url(&self, path: &str) -> Url {
        Url::parse(&format!("https://{HOST}:{}{path}", self.address.port())).unwrap()
    }

    fn requests(&self) -> usize {
        self.state.requests.load(Ordering::SeqCst)
    }

    /// A transport whose resolver answers `answers` instead of DNS (still
    /// screened), and which reaches this server at `HOST`.
    fn transport(
        &self,
        config: TransportConfig,
        answers: &[(&str, &[IpAddr])],
    ) -> ReqwestTransport {
        let mut resolver = PublicResolver::new().unwrap();
        resolver.answers = answers
            .iter()
            .map(|(name, addresses)| ((*name).to_owned(), addresses.to_vec()))
            .collect::<HashMap<_, _>>();
        let client = client_builder(&config, resolver)
            .resolve(HOST, self.address)
            .tls_certs_only([reqwest::Certificate::from_pem(CA).unwrap()])
            .tls_danger_accept_invalid_hostnames(true)
            .build()
            .unwrap();
        ReqwestTransport::with_client(client, &config)
    }
}

fn full(bytes: impl Into<Bytes>) -> ServerBody {
    Full::new(bytes.into()).boxed_unsync()
}

fn gzipped() -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(GZIP_TEXT).unwrap();
    encoder.finish().unwrap()
}

async fn answer(state: &State, request: http::Request<Incoming>) -> http::Response<ServerBody> {
    state.requests.fetch_add(1, Ordering::SeqCst);
    let response = http::Response::builder();
    match request.uri().path() {
        "/ok" => response.body(full(OK_BODY)).unwrap(),
        "/moved" => response
            .status(StatusCode::FOUND)
            .header(http::header::LOCATION, "https://elsewhere.example.com/")
            .body(full(""))
            .unwrap(),
        "/echo" => {
            let (parts, body) = request.into_parts();
            let body = body.collect().await.unwrap().to_bytes();
            *state.echoed.lock().unwrap() = Some(Seen {
                method: parts.method,
                headers: parts.headers,
                body: body.clone(),
            });
            response.body(full(body)).unwrap()
        }
        "/gzip" => response
            .header(http::header::CONTENT_ENCODING, "gzip")
            .header(http::header::CONTENT_TYPE, "text/plain")
            .body(full(gzipped()))
            .unwrap(),
        // 17 bytes with a Content-Length.
        "/big" => response.body(full("seventeen bytes!!")).unwrap(),
        // 20 bytes in two chunks, no Content-Length.
        "/big-chunked" => {
            let chunks = futures::stream::iter([
                Ok(Frame::data(Bytes::from_static(b"ten bytes!"))),
                Ok(Frame::data(Bytes::from_static(b"ten more!!"))),
            ]);
            response
                .body(StreamBody::new(chunks).boxed_unsync())
                .unwrap()
        }
        "/drip" => {
            let chunks = state.drip.lock().unwrap().take().unwrap();
            let chunks = chunks.map(|chunk| Ok(Frame::data(chunk)));
            response
                .body(StreamBody::new(chunks).boxed_unsync())
                .unwrap()
        }
        // A head and nothing more.
        "/hang" => std::future::pending().await,
        // A head and a first chunk, then nothing more.
        "/stall" => {
            let chunks = futures::stream::iter([Ok(Frame::data(Bytes::from_static(b"first")))])
                .chain(futures::stream::pending());
            response
                .body(StreamBody::new(chunks).boxed_unsync())
                .unwrap()
        }
        _ => response
            .status(StatusCode::NOT_FOUND)
            .body(full(""))
            .unwrap(),
    }
}

fn get(url: &Url) -> http::Request<Bytes> {
    http::Request::get(url.as_str()).body(Bytes::new()).unwrap()
}

fn small_cap() -> TransportConfig {
    TransportConfig {
        max_buffered_body: 16,
        ..TransportConfig::default()
    }
}

fn short_reads() -> TransportConfig {
    TransportConfig {
        read_timeout: Duration::from_millis(200),
        ..TransportConfig::default()
    }
}

#[tokio::test]
async fn passes_the_transport_contract() {
    let server = Server::start().await;
    let transport = server.transport(TransportConfig::default(), &[]);
    let env = TransportEnv {
        ok: server.url("/ok"),
        ok_body: Bytes::from_static(OK_BODY),
        redirecting: server.url("/moved"),
        private: TransportEnv::private_addresses(),
    };

    transport_contract(&transport, &env).await;

    assert_eq!(server.requests(), 4, "only ok and redirecting were reached");
}

#[tokio::test]
async fn private_destinations_are_invalid_before_sending() {
    let server = Server::start().await;
    let transport = server.transport(TransportConfig::default(), &[]);
    for url in TransportEnv::private_addresses() {
        let send = transport.send(get(&url)).await;
        assert!(
            matches!(send, Err(Error::Invalid(_))),
            "send {url}: {send:?}"
        );
        let stream = transport.stream(get(&url)).await;
        assert!(matches!(stream, Err(Error::Invalid(_))), "stream {url}");
    }
}

#[tokio::test]
async fn a_name_with_any_private_address_is_refused_whole() {
    let server = Server::start().await;
    let public: IpAddr = "93.184.215.14".parse().unwrap();
    let private: IpAddr = "10.0.0.1".parse().unwrap();
    let loopback: IpAddr = "::1".parse().unwrap();
    let transport = server.transport(
        TransportConfig::default(),
        &[
            ("mixed.example.com", &[public, private]),
            ("loopback.example.com", &[loopback]),
        ],
    );

    for host in ["mixed.example.com", "loopback.example.com"] {
        let url = Url::parse(&format!("https://{host}/")).unwrap();
        let send = transport.send(get(&url)).await;
        assert!(
            matches!(send, Err(Error::Invalid(_))),
            "send {host}: {send:?}"
        );
        let stream = transport.stream(get(&url)).await;
        assert!(matches!(stream, Err(Error::Invalid(_))), "stream {host}");
    }
}

#[test]
fn the_resolver_allows_only_public_addresses() {
    let table: &[(&str, bool)] = &[
        // public
        ("93.184.215.14", true),
        ("8.8.8.8", true),
        ("2606:4700:4700::1111", true),
        ("::ffff:8.8.8.8", true),
        ("64:ff9b::808:808", true),
        // IPv4 special-purpose
        ("0.0.0.0", false),
        ("0.1.2.3", false),
        ("127.0.0.1", false),
        ("127.1.2.3", false),
        ("10.0.0.1", false),
        ("172.16.0.1", false),
        ("172.31.255.255", false),
        ("192.168.1.1", false),
        ("169.254.169.254", false),
        ("100.64.0.1", false),
        ("100.127.255.254", false),
        ("192.0.0.8", false),
        ("192.0.2.1", false),
        ("198.51.100.1", false),
        ("203.0.113.1", false),
        ("198.18.0.1", false),
        ("198.19.255.255", false),
        ("224.0.0.1", false),
        ("239.255.255.250", false),
        ("240.0.0.1", false),
        ("255.255.255.255", false),
        // IPv6 special-purpose
        ("::", false),
        ("::1", false),
        ("fd00::1", false),
        ("fc00::1", false),
        ("fd00:ec2::254", false),
        ("fe80::1", false),
        ("ff02::1", false),
        ("2001:db8::1", false),
        ("3fff::1", false),
        ("2001:2::1", false),
        ("2001::1", false),
        // IPv6 wrapping a private IPv4 address
        ("::ffff:10.0.0.1", false),
        ("::ffff:127.0.0.1", false),
        ("::ffff:169.254.169.254", false),
        ("::10.0.0.1", false),
        ("::127.0.0.1", false),
        ("64:ff9b::a00:1", false),
        ("64:ff9b::7f00:1", false),
        ("64:ff9b:1::1", false),
        ("2002:a00:1::1", false),
    ];
    for (address, allowed) in table {
        let address: IpAddr = address.parse().unwrap();
        assert_eq!(
            screen("host.example.com", vec![address]).is_ok(),
            *allowed,
            "{address}"
        );
    }
}

#[test]
fn one_refused_address_refuses_the_whole_answer() {
    let public: IpAddr = "8.8.8.8".parse().unwrap();
    let private: IpAddr = "192.168.0.1".parse().unwrap();
    assert!(screen("h.example.com", vec![public, private]).is_err());
    assert!(screen("h.example.com", vec![private, public]).is_err());
    assert_eq!(screen("h.example.com", vec![public]).unwrap(), vec![public]);
}

#[test]
fn internal_names_are_refused() {
    for name in [
        "localhost",
        "localhost.",
        "api.localhost",
        "printer.local",
        "box.localdomain",
        "metadata.google.internal",
        "ip-10-0-0-1.ec2.internal",
        "router.home.arpa",
        "nas.lan",
        "redis",
        "metadata.",
    ] {
        assert!(is_internal_name(name), "{name}");
    }
    for name in [
        "api.example.com",
        "example.com.",
        "notlocalhost.com",
        "internal.example.com",
        "mylan.io",
    ] {
        assert!(!is_internal_name(name), "{name}");
    }
}

#[tokio::test]
async fn only_https_is_sent() {
    let server = Server::start().await;
    let transport = server.transport(TransportConfig::default(), &[]);
    let mut url = server.url("/ok");
    url.set_scheme("http").unwrap();

    let send = transport.send(get(&url)).await;
    assert!(matches!(send, Err(Error::Invalid(_))), "{send:?}");
    assert!(matches!(
        transport.stream(get(&url)).await,
        Err(Error::Invalid(_))
    ));
    assert_eq!(server.requests(), 0);
}

#[tokio::test]
async fn urls_with_credentials_or_without_a_host_are_refused() {
    let server = Server::start().await;
    let transport = server.transport(TransportConfig::default(), &[]);
    let mut url = server.url("/ok");
    url.set_username("user").unwrap();
    url.set_password(Some("secret")).unwrap();

    assert!(matches!(
        transport.send(get(&url)).await,
        Err(Error::Invalid(_))
    ));
    let relative = http::Request::get("/ok").body(Bytes::new()).unwrap();
    assert!(matches!(
        transport.send(relative).await,
        Err(Error::Invalid(_))
    ));
    assert_eq!(server.requests(), 0);
}

#[tokio::test]
async fn method_headers_and_body_go_out_as_given() {
    let server = Server::start().await;
    let transport = server.transport(TransportConfig::default(), &[]);
    let request = http::Request::builder()
        .method(Method::PATCH)
        .uri(server.url("/echo").as_str())
        .header("content-type", "application/json")
        .header("x-provider-version", "2022-06-28")
        .header("x-repeated", "one")
        .header("x-repeated", "two")
        .header("authorization", "Bearer provider-token")
        .body(Bytes::from_static(b"{\"a\":1}"))
        .unwrap();
    let sent = request.headers().clone();

    let response = transport.send(request).await.unwrap();

    assert_eq!(response.body(), &Bytes::from_static(b"{\"a\":1}"));
    let seen = server.state.echoed.lock().unwrap().take().unwrap();
    assert_eq!(seen.method, Method::PATCH);
    assert_eq!(seen.body, Bytes::from_static(b"{\"a\":1}"));
    for name in sent.keys() {
        let sent_values: Vec<_> = sent.get_all(name).iter().collect();
        let seen_values: Vec<_> = seen.headers.get_all(name).iter().collect();
        assert_eq!(sent_values, seen_values, "{name}");
    }
    for added in ["accept-encoding", "traceparent", "proxy-authorization"] {
        assert!(!seen.headers.contains_key(added), "{added} was added");
    }
}

#[tokio::test]
async fn no_authorization_is_added() {
    let server = Server::start().await;
    let transport = server.transport(TransportConfig::default(), &[]);

    transport.send(get(&server.url("/echo"))).await.unwrap();

    let seen = server.state.echoed.lock().unwrap().take().unwrap();
    assert!(!seen.headers.contains_key(http::header::AUTHORIZATION));
    assert!(!seen.headers.contains_key(http::header::ACCEPT_ENCODING));
    assert_eq!(seen.headers[http::header::USER_AGENT], "macro-connector");
}

#[tokio::test]
async fn compressed_bodies_pass_through_untouched() {
    let server = Server::start().await;
    let transport = server.transport(TransportConfig::default(), &[]);
    let compressed = Bytes::from(gzipped());

    let sent = transport.send(get(&server.url("/gzip"))).await.unwrap();
    assert_eq!(sent.headers()[http::header::CONTENT_ENCODING], "gzip");
    assert_eq!(
        sent.headers()[http::header::CONTENT_LENGTH],
        compressed.len().to_string().as_str()
    );
    assert_eq!(sent.body(), &compressed);

    let streamed = transport.stream(get(&server.url("/gzip"))).await.unwrap();
    assert_eq!(streamed.headers()[http::header::CONTENT_ENCODING], "gzip");
    let body = streamed.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(body, compressed);
}

#[tokio::test]
async fn send_refuses_bodies_over_the_cap() {
    let server = Server::start().await;
    let transport = server.transport(small_cap(), &[]);

    let ok = transport.send(get(&server.url("/ok"))).await;
    assert!(matches!(ok, Err(Error::Invalid(_))), "21 bytes is over 16");
    let with_length = transport.send(get(&server.url("/big"))).await;
    assert!(
        matches!(with_length, Err(Error::Invalid(_))),
        "{with_length:?}"
    );
    let chunked = transport.send(get(&server.url("/big-chunked"))).await;
    assert!(matches!(chunked, Err(Error::Invalid(_))), "{chunked:?}");

    let roomy = server.transport(
        TransportConfig {
            max_buffered_body: 20,
            ..TransportConfig::default()
        },
        &[],
    );
    let at_cap = roomy.send(get(&server.url("/big-chunked"))).await.unwrap();
    assert_eq!(at_cap.body(), &Bytes::from_static(b"ten bytes!ten more!!"));
}

#[tokio::test]
async fn streams_have_no_cap() {
    let server = Server::start().await;
    let transport = server.transport(small_cap(), &[]);

    let response = transport
        .stream(get(&server.url("/big-chunked")))
        .await
        .unwrap();

    let body = response.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(body, Bytes::from_static(b"ten bytes!ten more!!"));
}

#[tokio::test]
async fn stream_returns_at_the_head_and_passes_chunks_as_they_come() {
    let server = Server::start().await;
    let transport = server.transport(TransportConfig::default(), &[]);
    let (chunks, receiver) = mpsc::unbounded();
    *server.state.drip.lock().unwrap() = Some(receiver);

    // No body has been sent yet: the head alone lets `stream` return.
    let response = transport.stream(get(&server.url("/drip"))).await.unwrap();
    assert_eq!(response.status(), 200);
    let mut body = response.into_body();

    chunks.unbounded_send(Bytes::from_static(b"first")).unwrap();
    let first = body.frame().await.unwrap().unwrap().into_data().unwrap();
    assert_eq!(first, Bytes::from_static(b"first"));

    // Sent only after the first chunk was read.
    chunks
        .unbounded_send(Bytes::from_static(b"second"))
        .unwrap();
    let second = body.frame().await.unwrap().unwrap().into_data().unwrap();
    assert_eq!(second, Bytes::from_static(b"second"));

    drop(chunks);
    assert!(body.frame().await.is_none());
}

#[tokio::test]
async fn a_head_that_never_comes_times_out() {
    let server = Server::start().await;
    let transport = server.transport(short_reads(), &[]);

    let stream = transport.stream(get(&server.url("/hang"))).await;
    assert!(matches!(stream, Err(Error::Unavailable)), "{stream:?}");
    let send = transport.send(get(&server.url("/hang"))).await;
    assert!(matches!(send, Err(Error::Unavailable)), "{send:?}");
}

#[tokio::test]
async fn send_has_an_overall_timeout() {
    let server = Server::start().await;
    let transport = server.transport(
        TransportConfig {
            send_timeout: Duration::from_millis(200),
            ..TransportConfig::default()
        },
        &[],
    );

    let send = transport.send(get(&server.url("/stall"))).await;
    assert!(matches!(send, Err(Error::Unavailable)), "{send:?}");
}

#[tokio::test]
async fn an_idle_stream_times_out() {
    let server = Server::start().await;
    let transport = server.transport(short_reads(), &[]);

    let response = transport.stream(get(&server.url("/stall"))).await.unwrap();
    let mut body = response.into_body();

    let first = body.frame().await.unwrap().unwrap().into_data().unwrap();
    assert_eq!(first, Bytes::from_static(b"first"));
    assert!(body.frame().await.unwrap().is_err(), "the idle read fails");
}

#[tokio::test]
async fn redirects_come_back_with_their_location() {
    let server = Server::start().await;
    let transport = server.transport(TransportConfig::default(), &[]);

    let response = transport.send(get(&server.url("/moved"))).await.unwrap();

    assert_eq!(response.status(), StatusCode::FOUND);
    assert_eq!(
        response.headers()[http::header::LOCATION],
        "https://elsewhere.example.com/"
    );
    assert_eq!(server.requests(), 1);
}
