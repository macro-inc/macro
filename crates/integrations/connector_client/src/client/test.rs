use std::collections::VecDeque;
use std::sync::Mutex;

use axum::body::Bytes as AxumBytes;
use axum::extract::{Request, State};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::{Value, json};

use super::*;
use crate::signer::LocalSigner;
use crate::wire::{ConnectionDetail, GrantAction};

pub(crate) const ISSUER: &str = "https://connect.example.com";
pub(crate) const CLIENT: &str = "macro-test";

/// A request the mock saw.
#[derive(Clone, Debug)]
pub(crate) struct Seen {
    pub(crate) method: Method,
    pub(crate) path_and_query: String,
    pub(crate) headers: HeaderMap,
    pub(crate) body: Vec<u8>,
}

impl Seen {
    /// The form body's field `name`.
    pub(crate) fn field(&self, name: &str) -> Option<String> {
        url::form_urlencoded::parse(&self.body)
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    }

    /// The DPoP proof's (header, claims).
    pub(crate) fn proof(&self) -> (Value, Value) {
        let proof = self
            .headers
            .get(crate::proofs::DPOP_HEADER)
            .and_then(|value| value.to_str().ok())
            .expect("a DPoP proof");
        decode(proof)
    }
}

/// A JWS's (header, claims), unverified.
pub(crate) fn decode(token: &str) -> (Value, Value) {
    let mut parts = token.split('.');
    let mut part = || {
        let bytes = URL_SAFE_NO_PAD
            .decode(parts.next().expect("a part"))
            .expect("base64url");
        serde_json::from_slice::<Value>(&bytes).expect("JSON")
    };
    (part(), part())
}

/// A scripted answer.
pub(crate) struct Answer {
    pub(crate) status: StatusCode,
    pub(crate) headers: Vec<(&'static str, &'static str)>,
    pub(crate) body: String,
}

pub(crate) fn answer(status: u16, headers: &[(&'static str, &'static str)], body: &str) -> Answer {
    Answer {
        status: StatusCode::from_u16(status).expect("a status"),
        headers: headers.to_vec(),
        body: body.to_owned(),
    }
}

#[derive(Default)]
struct Script {
    answers: Mutex<VecDeque<Answer>>,
    seen: Mutex<Vec<Seen>>,
}

/// A server answering each request with the next scripted answer.
pub(crate) struct Mock {
    pub(crate) client: ConnectorClient,
    pub(crate) signer: Arc<LocalSigner>,
    script: Arc<Script>,
}

impl Mock {
    pub(crate) async fn start(answers: Vec<Answer>) -> Mock {
        let script = Arc::new(Script {
            answers: Mutex::new(answers.into()),
            seen: Mutex::new(Vec::new()),
        });
        let app = axum::Router::new()
            .fallback(record)
            .with_state(script.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a port");
        let address = listener.local_addr().expect("an address");
        tokio::spawn(async move { axum::serve(listener, app).await });
        let base = format!("http://{address}");
        let endpoint = |path: &str| Url::parse(&format!("{base}{path}")).expect("a URL");
        let metadata = Metadata {
            issuer: ISSUER.into(),
            authorization_endpoint: Url::parse(&format!("{ISSUER}/authorize")).expect("a URL"),
            pushed_authorization_request_endpoint: endpoint("/par"),
            token_endpoint: endpoint("/token"),
            revocation_endpoint: endpoint("/revoke"),
            grant_management_endpoint: endpoint("/grants"),
            jwks_uri: Url::parse(&format!("{ISSUER}/jwks.json")).expect("a URL"),
            connector_proxy_endpoint: endpoint("/proxy"),
            connector_providers_endpoint: endpoint("/providers"),
            dpop_signing_alg_values_supported: vec!["ES256".into()],
            authorization_response_iss_parameter_supported: true,
        };
        let signer = Arc::new(LocalSigner::generate("macro-key-1").expect("a key"));
        let options = ClientOptions::default();
        let client = ConnectorClient::from_metadata(
            http_client(&options).expect("a client"),
            metadata,
            CLIENT,
            signer.clone(),
            options,
        );
        Mock {
            client,
            signer,
            script,
        }
    }

    pub(crate) fn seen(&self) -> Vec<Seen> {
        self.script.seen.lock().expect("unpoisoned").clone()
    }
}

async fn record(State(script): State<Arc<Script>>, request: Request) -> Response {
    let (parts, body) = request.into_parts();
    let body: AxumBytes = axum::body::to_bytes(body, usize::MAX)
        .await
        .unwrap_or_default();
    script.seen.lock().expect("unpoisoned").push(Seen {
        method: parts.method,
        path_and_query: parts
            .uri
            .path_and_query()
            .map(|p| p.as_str().to_owned())
            .unwrap_or_default(),
        headers: parts.headers,
        body: body.to_vec(),
    });
    let Some(next) = script.answers.lock().expect("unpoisoned").pop_front() else {
        return (StatusCode::IM_A_TEAPOT, "unscripted").into_response();
    };
    let mut response = (next.status, next.body).into_response();
    for (name, value) in next.headers {
        response.headers_mut().append(
            HeaderName::from_static(name),
            http::HeaderValue::from_static(value),
        );
    }
    response
}

use http::HeaderName;

const TOKEN: &str = r#"{"access_token":"at-1","token_type":"DPoP","expires_in":300,"refresh_token":"rt-1","grant_id":"g1","authorization_details":[{"type":"connection","provider":"fake","account":{"id":"u1","label":"u1@example.com"}}]}"#;

/// The token endpoint asks for a nonce; the client retries once with it,
/// with a new assertion and proof, and the assertion is RFC 10070's.
#[tokio::test]
async fn a_token_request_retries_once_with_the_nonce_given() {
    let mock = Mock::start(vec![
        answer(
            400,
            &[("dpop-nonce", "n1")],
            r#"{"error":"use_dpop_nonce"}"#,
        ),
        answer(200, &[], TOKEN),
    ])
    .await;
    let redirect = Url::parse("https://macro.example.com/app/connectors/callback").expect("a URL");
    let tokens = mock
        .client
        .exchange_code(
            &Secret::new("code-1"),
            &Secret::new("verifier-1"),
            &redirect,
        )
        .await
        .expect("tokens");
    assert_eq!(tokens.access_token.expose(), "at-1");
    assert_eq!(tokens.grant_id, Some(GrantId::parse("g1").expect("an id")));
    let granted = tokens.authorization_details.expect("details");
    assert_eq!(granted[0].provider_id(), Some("fake"));
    assert_eq!(
        granted[0].account.as_ref().map(|a| a.label.as_str()),
        Some("u1@example.com")
    );

    let seen = mock.seen();
    assert_eq!(seen.len(), 2);
    let (first, second) = (&seen[0], &seen[1]);
    assert_eq!(
        second.field("grant_type").as_deref(),
        Some("authorization_code")
    );
    assert_eq!(second.field("code").as_deref(), Some("code-1"));
    assert_eq!(second.field("code_verifier").as_deref(), Some("verifier-1"));
    assert_eq!(
        second.field("redirect_uri").as_deref(),
        Some(redirect.as_str())
    );
    assert_eq!(second.field("client_id").as_deref(), Some(CLIENT));
    assert_eq!(
        second.field("client_assertion_type").as_deref(),
        Some(ASSERTION_TYPE)
    );

    let (header, claims) = decode(&second.field("client_assertion").expect("an assertion"));
    assert_eq!(header["alg"], "ES256");
    assert_eq!(header["kid"], "macro-key-1");
    assert_eq!(claims["iss"], CLIENT);
    assert_eq!(claims["sub"], CLIENT);
    assert_eq!(claims["aud"], ISSUER);
    let lifetime = claims["exp"].as_u64().expect("exp") - claims["iat"].as_u64().expect("iat");
    assert!(lifetime <= 60);
    let (_, first_assertion) = decode(&first.field("client_assertion").expect("an assertion"));
    assert_ne!(first_assertion["jti"], claims["jti"]);

    let (proof_header, first_proof) = first.proof();
    assert_eq!(first_proof.get("nonce"), None);
    let (_, proof) = second.proof();
    assert_eq!(proof_header["typ"], "dpop+jwt");
    assert_eq!(proof_header["alg"], "ES256");
    assert_eq!(proof_header.get("kid"), None);
    let jwk: crate::jose::Jwk = serde_json::from_value(proof_header["jwk"].clone()).expect("a jwk");
    assert_eq!(
        (&jwk.x, &jwk.y),
        (&mock.signer.public_jwk().x, &mock.signer.public_jwk().y)
    );
    assert_eq!(proof["htm"], "POST");
    assert_eq!(proof["htu"], mock.client.metadata().token_endpoint.as_str());
    assert_eq!(proof["nonce"], "n1");
    assert_eq!(proof.get("ath"), None);
    assert_ne!(first_proof["jti"], proof["jti"]);
}

#[tokio::test]
async fn a_second_nonce_demand_is_not_retried_again() {
    let mock = Mock::start(vec![
        answer(
            400,
            &[("dpop-nonce", "n1")],
            r#"{"error":"use_dpop_nonce"}"#,
        ),
        answer(
            400,
            &[("dpop-nonce", "n2")],
            r#"{"error":"use_dpop_nonce"}"#,
        ),
    ])
    .await;
    let result = mock.client.refresh(&Secret::new("rt")).await;
    assert_eq!(
        result.map(|_| ()),
        Err(Error::OAuth(OAuthErrorCode::UseDpopNonce))
    );
    assert_eq!(mock.seen().len(), 2);
}

#[tokio::test]
async fn token_errors_are_their_oauth_codes() {
    let mock = Mock::start(vec![
        answer(
            400,
            &[],
            r#"{"error":"invalid_grant","error_description":"used"}"#,
        ),
        answer(400, &[], r#"{"error":"invalid_grant_id"}"#),
        answer(502, &[], "bad gateway"),
    ])
    .await;
    for expected in [
        Error::OAuth(OAuthErrorCode::InvalidGrant),
        Error::OAuth(OAuthErrorCode::InvalidGrantId),
        Error::Unavailable,
    ] {
        let result = mock.client.refresh(&Secret::new("rt")).await;
        assert_eq!(result.map(|_| ()), Err(expected));
    }
}

#[tokio::test]
async fn par_sends_the_request_and_the_browser_gets_only_client_id_and_request_uri() {
    let mock = Mock::start(vec![answer(
        201,
        &[],
        r#"{"request_uri":"urn:ietf:params:oauth:request_uri:abc","expires_in":60}"#,
    )])
    .await;
    let redirect = Url::parse("https://macro.example.com/app/connectors/callback").expect("a URL");
    let pkce = Pkce::generate();
    let state = random_state();
    let grant = GrantId::parse("g1").expect("an id");
    let details = [ConnectionDetail::provider("fake-mcp")];
    let par = mock
        .client
        .push_authorization_request(&AuthorizationRequest {
            redirect_uri: &redirect,
            state: &state,
            code_challenge: &pkce.challenge,
            authorization_details: &details,
            grant: Some((&grant, GrantAction::Replace)),
        })
        .await
        .expect("a request_uri");

    let seen = &mock.seen()[0];
    assert_eq!(seen.path_and_query, "/par");
    assert_eq!(seen.field("response_type").as_deref(), Some("code"));
    assert_eq!(seen.field("state").as_deref(), Some(state.expose()));
    assert_eq!(seen.field("code_challenge_method").as_deref(), Some("S256"));
    assert_eq!(
        seen.field("code_challenge"),
        Some(crate::jose::sha256_b64(pkce.verifier.expose().as_bytes()))
    );
    assert_eq!(seen.field("scope").as_deref(), Some("offline_access"));
    assert_eq!(seen.field("grant_id").as_deref(), Some("g1"));
    assert_eq!(
        seen.field("grant_management_action").as_deref(),
        Some("replace")
    );
    let details: Value =
        serde_json::from_str(&seen.field("authorization_details").expect("details")).expect("JSON");
    assert_eq!(
        details,
        json!([{"type": "connection", "provider": "fake-mcp"}])
    );
    assert!(seen.field("client_assertion").is_some());
    assert!(seen.headers.contains_key("dpop"));

    let url = mock.client.authorize_url(&par.request_uri);
    let pairs: Vec<(String, String)> = url
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    assert_eq!(
        pairs,
        vec![
            ("client_id".into(), CLIENT.into()),
            (
                "request_uri".into(),
                "urn:ietf:params:oauth:request_uri:abc".into()
            ),
        ]
    );
    assert_eq!(url.path(), "/authorize");
}

#[tokio::test]
async fn deleting_a_grant_reads_what_happened_at_the_vendor() {
    let mock = Mock::start(vec![
        answer(200, &[], r#"{"vendor_revoke":"revoked"}"#),
        answer(204, &[("connector-vendor-revoke", "failed")], ""),
        answer(204, &[], ""),
        answer(404, &[], ""),
    ])
    .await;
    let token = Secret::new("mgmt-token");
    let grant = GrantId::parse("g1").expect("an id");
    for expected in [
        Ok(VendorRevoke::Revoked),
        Ok(VendorRevoke::Failed),
        Ok(VendorRevoke::NotRevocable),
        Err(Error::NotFound),
    ] {
        assert_eq!(mock.client.delete_grant(&token, &grant).await, expected);
    }
    let seen = &mock.seen()[0];
    assert_eq!(seen.method, Method::DELETE);
    assert_eq!(seen.path_and_query, "/grants/g1");
    assert_eq!(
        seen.headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok()),
        Some("DPoP mgmt-token")
    );
    let (_, proof) = seen.proof();
    assert_eq!(proof["htm"], "DELETE");
    assert_eq!(proof["ath"], crate::jose::sha256_b64(b"mgmt-token"));
}

#[tokio::test]
async fn a_resource_call_retries_a_dpop_nonce_challenge_once() {
    let mock = Mock::start(vec![
        answer(
            401,
            &[
                ("www-authenticate", r#"DPoP error="use_dpop_nonce""#),
                ("dpop-nonce", "rs-1"),
            ],
            "",
        ),
        answer(
            200,
            &[],
            r#"[{"id":"fake","name":"Fake","icon_url":null,"scopes":[],"api":true,"mcp":["fake"]}]"#,
        ),
        answer(
            401,
            &[("www-authenticate", r#"DPoP error="invalid_token""#)],
            "",
        ),
    ])
    .await;
    let token = Secret::new("catalog");
    let providers = mock.client.providers(&token).await.expect("providers");
    assert_eq!(providers[0].id, "fake");
    let (_, proof) = mock.seen()[1].proof();
    assert_eq!(proof["nonce"], "rs-1");
    assert_eq!(
        mock.client.providers(&token).await.map(|_| ()),
        Err(Error::InvalidToken)
    );
}

#[tokio::test]
async fn discovery_refuses_metadata_naming_another_issuer() {
    let url = "https://api.example.com/x";
    let metadata = json!({
        "issuer": "https://evil.example.com",
        "authorization_endpoint": url,
        "pushed_authorization_request_endpoint": url,
        "token_endpoint": url,
        "revocation_endpoint": url,
        "grant_management_endpoint": url,
        "jwks_uri": url,
        "connector_proxy_endpoint": url,
        "connector_providers_endpoint": url,
    });
    let mock = Mock::start(vec![answer(200, &[], &metadata.to_string())]).await;
    let mut url = mock.client.metadata().token_endpoint.clone();
    url.set_path("/.well-known/oauth-authorization-server");
    let result = ConnectorClient::discover(
        ISSUER,
        Some(url),
        CLIENT,
        mock.signer.clone(),
        ClientOptions::default(),
    )
    .await;
    assert!(matches!(result, Err(Error::Invalid(_))));
}

#[test]
fn only_a_dpop_challenge_is_the_connectors() {
    let mut bearer = HeaderMap::new();
    bearer.insert(
        header::WWW_AUTHENTICATE,
        http::HeaderValue::from_static(r#"Bearer error="invalid_token""#),
    );
    assert_eq!(resource_challenge(StatusCode::UNAUTHORIZED, &bearer), None);
    assert_eq!(
        resource_challenge(StatusCode::UNAUTHORIZED, &HeaderMap::new()),
        None
    );
    let mut dpop = HeaderMap::new();
    dpop.insert(
        header::WWW_AUTHENTICATE,
        http::HeaderValue::from_static(r#"DPoP error="invalid_token", algs="ES256""#),
    );
    assert_eq!(
        resource_challenge(StatusCode::UNAUTHORIZED, &dpop),
        Some(Challenge::InvalidToken)
    );
    assert_eq!(resource_challenge(StatusCode::FORBIDDEN, &dpop), None);
}

#[tokio::test]
async fn providers_preserve_public_icon_urls_and_allow_missing_icons() {
    let mock = Mock::start(vec![answer(
        200, &[],
        r#"[{"id":"fake","name":"Fake","icon_url":"https://public.example/icons/fake.svg?v=abc123","api":true,"mcp":[]},{"id":"another","name":"Another","api":false,"mcp":["another"]}]"#,
    )]).await;
    let providers = mock
        .client
        .providers(&Secret::new("catalog"))
        .await
        .unwrap();
    assert_eq!(
        providers[0].icon_url.as_ref().unwrap().as_str(),
        "https://public.example/icons/fake.svg?v=abc123"
    );
    assert_eq!(providers[1].icon_url, None);
}

/// The usage contract's catalog: what a grant reaches is `api` and the MCP
/// servers by name; the old `kind` and `mcp_url` fields are ignored.
#[tokio::test]
async fn providers_list_the_api_and_mcp_servers_a_grant_reaches() {
    let mock = Mock::start(vec![answer(
        200, &[],
        r#"[{"id":"google-drive","name":"Google Drive","icon_url":null,"scopes":[{"scope":"https://www.googleapis.com/auth/drive","description":"Drive"}],"api":true,"mcp":["drive"],"kind":"api","mcp_url":"https://drivemcp.googleapis.com/mcp/v1"},{"id":"asana-mcp","name":"Asana","icon_url":null,"scopes":[],"api":false,"mcp":["asana"]}]"#,
    )]).await;
    let providers = mock
        .client
        .providers(&Secret::new("catalog"))
        .await
        .unwrap();
    assert!(providers[0].api);
    assert_eq!(providers[0].mcp, ["drive"]);
    assert_eq!(
        providers[0].scopes[0].scope,
        "https://www.googleapis.com/auth/drive"
    );
    assert!(!providers[1].api);
    assert_eq!(providers[1].mcp, ["asana"]);
}

/// Everything logged while a test runs, as text (spans' fields included).
#[derive(Clone, Default)]
pub(crate) struct Logs(Arc<Mutex<Vec<u8>>>);

impl Logs {
    /// Captures this thread's logs at every level until the guard drops.
    pub(crate) fn capture() -> (Logs, tracing::subscriber::DefaultGuard) {
        let logs = Logs::default();
        let writer = logs.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        (logs, tracing::subscriber::set_default(subscriber))
    }

    pub(crate) fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().expect("unpoisoned")).into_owned()
    }
}

impl std::io::Write for Logs {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("unpoisoned").extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A refused PAR (here an unregistered `redirect_uri`) is diagnosable from
/// the log: code, description and URI, and nothing the request carried that
/// is secret.
#[tokio::test]
async fn a_refusal_logs_its_code_description_and_uri_and_no_secret() {
    let (logs, _guard) = Logs::capture();
    let mock = Mock::start(vec![answer(
        400,
        &[],
        r#"{"error":"invalid_request","error_description":"redirect_uri is not registered for this client","error_uri":"https://connect.example.com/docs/errors#redirect_uri"}"#,
    )])
    .await;
    let redirect = Url::parse("https://macro.example.com/app/connectors/callback").expect("a URL");
    let pkce = Pkce::generate();
    let state = random_state();
    let details = [ConnectionDetail::provider("fake-mcp")];
    let result = mock
        .client
        .push_authorization_request(&AuthorizationRequest {
            redirect_uri: &redirect,
            state: &state,
            code_challenge: &pkce.challenge,
            authorization_details: &details,
            grant: None,
        })
        .await;
    assert_eq!(
        result.map(|_| ()),
        Err(Error::OAuth(OAuthErrorCode::InvalidRequest))
    );

    let text = logs.text();
    assert!(text.contains("the connector refused"), "{text}");
    assert!(text.contains("InvalidRequest"), "{text}");
    assert!(
        text.contains("redirect_uri is not registered for this client"),
        "{text}"
    );
    assert!(
        text.contains("https://connect.example.com/docs/errors#redirect_uri"),
        "{text}"
    );
    let seen = &mock.seen()[0];
    let proof = seen
        .headers
        .get(crate::proofs::DPOP_HEADER)
        .and_then(|value| value.to_str().ok())
        .expect("a proof");
    let secrets = [
        seen.field("client_assertion").expect("an assertion"),
        proof.to_owned(),
        state.expose().to_owned(),
        pkce.verifier.expose().to_owned(),
        String::from_utf8_lossy(&seen.body).into_owned(),
    ];
    for secret in secrets {
        assert!(!text.contains(&secret), "the log carries {secret}: {text}");
    }
}

/// A refused code exchange logs no code, verifier, assertion or proof.
#[tokio::test]
async fn a_refused_code_exchange_logs_no_secret() {
    let (logs, _guard) = Logs::capture();
    let mock = Mock::start(vec![answer(
        400,
        &[],
        r#"{"error":"invalid_grant","error_description":"the code was already used"}"#,
    )])
    .await;
    let redirect = Url::parse("https://macro.example.com/app/connectors/callback").expect("a URL");
    let result = mock
        .client
        .exchange_code(
            &Secret::new("code-secret-1"),
            &Secret::new("verifier-secret-1"),
            &redirect,
        )
        .await;
    assert_eq!(
        result.map(|_| ()),
        Err(Error::OAuth(OAuthErrorCode::InvalidGrant))
    );

    let text = logs.text();
    assert!(text.contains("the code was already used"), "{text}");
    let seen = &mock.seen()[0];
    let proof = seen
        .headers
        .get(crate::proofs::DPOP_HEADER)
        .and_then(|value| value.to_str().ok())
        .expect("a proof");
    let secrets = [
        "code-secret-1".to_owned(),
        "verifier-secret-1".to_owned(),
        seen.field("client_assertion").expect("an assertion"),
        proof.to_owned(),
    ];
    for secret in secrets {
        assert!(!text.contains(&secret), "the log carries {secret}: {text}");
    }
}

/// A long or multi-line description is cut and kept on one line.
#[test]
fn connector_text_is_cut_and_kept_on_one_line() {
    let long = "x".repeat(LOGGED_TEXT_CHARS + 50);
    let logged = loggable(&long);
    assert_eq!(logged.chars().count(), LOGGED_TEXT_CHARS + 1);
    assert!(logged.ends_with('…'));
    assert_eq!(loggable("bad\nredirect_uri\r"), "badredirect_uri");
    assert_eq!(loggable("short"), "short");
}

/// The proxy's own `invalid` answer logs its message.
#[test]
fn a_marked_invalid_answer_logs_its_message() {
    let (logs, _guard) = Logs::capture();
    let mut headers = HeaderMap::new();
    headers.insert(
        crate::wire::ERROR_HEADER,
        http::HeaderValue::from_static("invalid"),
    );
    let error = service_error(
        StatusCode::BAD_REQUEST,
        &headers,
        br#"{"Invalid":"the provider id is unknown"}"#,
    );
    assert_eq!(
        error,
        Some(Error::Invalid("the provider id is unknown".into()))
    );
    let text = logs.text();
    assert!(text.contains("the provider id is unknown"), "{text}");
    assert!(
        text.contains("kind=\"invalid\"") || text.contains("kind=invalid"),
        "{text}"
    );
}
