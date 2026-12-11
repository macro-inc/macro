//! A connected app held at the connector service: every request is signed as
//! it is sent, and a DPoP nonce demand is answered once.

use super::*;
use integrations_core::models::RequestSigner;
use std::sync::atomic::{AtomicUsize, Ordering};

const CONNECTOR: &str = "http://connector:8080";

/// Signs with a counter, so each send's proof is told apart; recovers from a
/// DPoP challenge only.
#[derive(Default)]
struct CountingSigner {
    signed: AtomicUsize,
    recovered: Mutex<Vec<String>>,
    answered: Mutex<Vec<StatusCode>>,
}

#[async_trait::async_trait]
impl RequestSigner for CountingSigner {
    fn identity(&self) -> &str {
        "grant-1"
    }

    async fn headers(&self, _method: &Method, _url: &Url) -> Result<HeaderMap, rootcause::Report> {
        let n = self.signed.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(header_map(&[
            ("authorization", "DPoP grant-access-token"),
            ("dpop", &format!("proof-{n}")),
        ]))
    }

    async fn recover(&self, _url: &Url, www_authenticate: &str) -> bool {
        self.recovered
            .lock()
            .expect("lock")
            .push(www_authenticate.to_owned());
        www_authenticate.starts_with("DPoP")
    }

    async fn answered(&self, status: StatusCode, _headers: &HeaderMap) {
        self.answered.lock().expect("lock").push(status);
    }
}

/// Resolves every app to the connector, signed by `signer`.
struct ConnectorCredentials(Arc<CountingSigner>);

impl McpCredentials for ConnectorCredentials {
    async fn resolve(
        &self,
        _owner: &MacroUserIdStr<'static>,
        _caller: McpCaller,
        _selection: &Selection,
        _destination: &McpDestination,
    ) -> Result<McpResolution, EgressError> {
        let connector = Url::parse(CONNECTOR).expect("a url");
        UpstreamCall::signed(
            connector.join("/proxy/").expect("a url"),
            self.0.clone() as Arc<dyn RequestSigner>,
            &connector,
            true,
        )
        .map(McpResolution::Connected)
    }
}

/// Answers each send with the next status (and challenge), keeping what it
/// was sent.
struct ScriptedForwarder {
    answers: Mutex<Vec<(StatusCode, Option<&'static str>)>>,
    sent: Mutex<Vec<(HeaderMap, bool, bytes::Bytes)>>,
}

impl ScriptedForwarder {
    fn answering(answers: Vec<(StatusCode, Option<&'static str>)>) -> Self {
        Self {
            answers: Mutex::new(answers),
            sent: Mutex::default(),
        }
    }
}

impl Forwarder for ScriptedForwarder {
    async fn forward(&self, request: ProxyRequest) -> Result<ProxyResponse, EgressError> {
        let (parts, body) = request.into_parts();
        let body = body.collect().await.expect("body").to_bytes();
        let marked = parts.extensions.get::<ConnectorCall>().is_some();
        self.sent
            .lock()
            .expect("lock")
            .push((parts.headers, marked, body));
        let (status, challenge) = self.answers.lock().expect("lock").remove(0);
        let mut response = http::Response::new(empty_body());
        *response.status_mut() = status;
        if let Some(challenge) = challenge {
            response.headers_mut().insert(
                http::header::WWW_AUTHENTICATE,
                HeaderValue::from_static(challenge),
            );
        }
        Ok(response)
    }
}

const CALL: &str = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"echo"}}"#;

/// An agent chat's MCP call reaches the connector with the grant's token and
/// a proof signed for it, never the sandbox's token, through the client for
/// Macro's own services.
#[tokio::test]
async fn an_agents_call_to_a_connector_app_is_signed_as_it_is_sent() {
    let signer = Arc::new(CountingSigner::default());
    let service = EgressServiceImpl::new(
        StubSessions::granting_with(selected(&[("fake", "Fake App")])),
        ConnectorCredentials(signer.clone()),
        SpyGithubTokens::default(),
        ScriptedForwarder::answering(vec![(StatusCode::OK, None)]),
    );
    let mut request = json_request(CALL);
    request.headers_mut().insert(
        AUTHORIZATION,
        HeaderValue::from_static("Bearer sandbox-token"),
    );

    let response = service
        .proxy(
            &SessionToken::new("token"),
            EgressTarget::McpServer(McpDestination::Connected(
                McpServerSlug::parse("fake").expect("slug"),
            )),
            request,
        )
        .await
        .expect("proxied");

    assert_eq!(response.status(), StatusCode::OK);
    let sent = service.forward.sent.lock().expect("lock");
    assert_eq!(sent.len(), 1);
    let (headers, marked, body) = &sent[0];
    assert_eq!(headers[AUTHORIZATION], "DPoP grant-access-token");
    assert_eq!(headers["dpop"], "proof-1");
    assert!(marked, "sent through the connector client");
    assert_eq!(body.as_ref(), CALL.as_bytes());
    // The signer hears every answer, so a grant the connector refuses is marked.
    assert_eq!(*signer.answered.lock().expect("lock"), [StatusCode::OK]);
}

/// A nonce demand is answered once, with the same body and a new proof.
#[tokio::test]
async fn a_dpop_nonce_demand_is_signed_anew_and_sent_once_more() {
    let signer = Arc::new(CountingSigner::default());
    let service = EgressServiceImpl::new(
        StubSessions::granting_with(selected(&[("fake", "Fake App")])),
        ConnectorCredentials(signer.clone()),
        SpyGithubTokens::default(),
        ScriptedForwarder::answering(vec![
            (
                StatusCode::UNAUTHORIZED,
                Some(r#"DPoP error="use_dpop_nonce""#),
            ),
            (
                StatusCode::UNAUTHORIZED,
                Some(r#"DPoP error="use_dpop_nonce""#),
            ),
        ]),
    );

    let response = service
        .proxy(
            &SessionToken::new("token"),
            EgressTarget::McpServer(McpDestination::Connected(
                McpServerSlug::parse("fake").expect("slug"),
            )),
            json_request(CALL),
        )
        .await
        .expect("proxied");

    // Retried once, then the refusal is the answer.
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    let sent = service.forward.sent.lock().expect("lock");
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].0["dpop"], "proof-1");
    assert_eq!(sent[1].0["dpop"], "proof-2");
    assert_eq!(sent[1].2.as_ref(), CALL.as_bytes());
    assert_eq!(signer.recovered.lock().expect("lock").len(), 1);
}
