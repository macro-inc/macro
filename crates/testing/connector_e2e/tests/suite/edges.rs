//! The private API's refusals and the proxy's promises, with the real core
//! behind the routers.

use bytes::Bytes;
use connector_core::model::{Connection, ConnectionId, Error, SessionOutcome, Status};
use connector_core::ports::outbound::Clock;
use connector_e2e::Stack;
use connector_e2e::api::request;
use connector_e2e::browser;
use connector_e2e::rows;
use connector_testkit::modes::{self, Mode};
use connector_testkit::vendor::StreamMode;
use connector_testkit::world::call::{api_def, fixed_api_host, identify_request};
use connector_testkit::world::{DEV_ORIGIN, LEGACY_DEV_ORIGIN, PROD_ORIGIN};
use futures::FutureExt;
use http::{Method, StatusCode};
use http_body_util::BodyExt;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use url::Url;

use super::{SEED, ada, eve};

/// A stack with `oauth_code` (one fixed API host, no allowed hosts) and
/// `oauth_pkce_rotating` (allowed host `gmail.googleapis.com`).
async fn stack(pool_opts: PgPoolOptions, connect: PgConnectOptions) -> Stack {
    Stack::new(
        pool_opts,
        connect,
        SEED,
        PROD_ORIGIN,
        vec![modes::oauth_code(), modes::oauth_pkce_rotating()],
    )
    .await
}

async fn connected(stack: &Stack, name: &str) -> (Mode, Connection) {
    let mode = stack.mode(name).clone();
    let conn = stack.connect_ok(&ada(), &mode, "alice").await;
    (mode, conn)
}

fn get(uri: &str) -> http::Request<Bytes> {
    http::Request::get(uri)
        .header(http::header::ACCEPT, "application/json")
        .body(Bytes::new())
        .expect("a request")
}

fn routes(id: &ConnectionId) -> Vec<(Method, String)> {
    vec![
        (Method::GET, "/providers".into()),
        (Method::POST, "/connect/oauth_code".into()),
        (Method::GET, "/connections".into()),
        (Method::GET, format!("/connections/{}", id.0)),
        (Method::DELETE, format!("/connections/{}", id.0)),
        (
            Method::GET,
            format!("/connections/{}/proxy/v1/users/me", id.0),
        ),
        (Method::POST, format!("/connections/{}/proxy/", id.0)),
    ]
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn a_missing_or_refused_macro_token_is_401_on_every_route_and_reaches_nothing(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    let stack = stack(pool_opts, connect).await;
    let (_, conn) = connected(&stack, "oauth_code").await;
    let sent = stack.vendor.requests().len();
    let an_hour_ago = stack.clock.now() - 3600;
    let tokens: Vec<(&str, Option<String>)> = vec![
        ("no token", None),
        ("not a JWT", Some("garbage".into())),
        ("expired", Some(stack.token_issued_at(&ada(), an_hour_ago))),
        (
            "signed with another key under the same kid",
            Some(stack.forged_token(&ada())),
        ),
        ("a Macro session token", Some(stack.session_token(&ada()))),
        (
            "a token for another audience",
            Some(stack.token_for_audience(&ada(), "connector-service-prod")),
        ),
    ];
    for (method, path) in routes(&conn.id) {
        for (what, token) in &tokens {
            let body = (method == Method::POST).then(|| serde_json::json!({}));
            let reply = stack
                .private(request(method.clone(), &path, token.as_deref(), body))
                .await;
            let error = reply.error();
            assert!(
                error.as_ref().is_some_and(|e| e.is(401, "invalid")),
                "{method} {path} with {what}: {} {:?} {}",
                reply.status,
                reply.headers,
                reply.text()
            );
            assert!(
                matches!(error.and_then(|e| e.error), Some(Error::Invalid(_))),
                "{method} {path} with {what}: the body is Invalid"
            );
            assert_eq!(
                reply.header("www-authenticate"),
                Some("Bearer"),
                "{method} {path} with {what}"
            );
        }
    }
    assert_eq!(
        stack.vendor.requests().len(),
        sent,
        "nothing reached a vendor"
    );
    assert!(rows::connection(&stack.pool, &conn.id).await.is_some());
    assert_eq!(stack.get(&ada(), &conn.id).await, Ok(conn));
    stack.finish().await;
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn another_users_connection_and_session_are_not_found_and_reach_no_vendor(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    let stack = stack(pool_opts, connect).await;
    let (mode, conn) = connected(&stack, "oauth_code").await;
    let session = stack.begin(&ada(), &mode).await.expect("begin");
    let sent = stack.vendor.requests().len();

    let got = stack.get(&eve(), &conn.id).await;
    assert!(
        got.as_ref().is_err_and(|e| e.is(404, "not_found")),
        "{got:?}"
    );
    let called = stack.call_api(&eve(), &conn.id, &mode).await;
    assert!(
        called.as_ref().is_err_and(|e| e.is(404, "not_found")),
        "{called:?}"
    );
    let dropped = stack.disconnect(&eve(), &conn.id).await;
    assert!(
        dropped.as_ref().is_err_and(|e| e.is(404, "not_found")),
        "{dropped:?}"
    );
    let outcome = stack.outcome(&eve(), &session.id).await;
    assert!(
        outcome.as_ref().is_err_and(|e| e.is(404, "not_found")),
        "{outcome:?}"
    );
    assert_eq!(stack.list(&eve()).await, Ok(Vec::new()));

    assert_eq!(
        stack.vendor.requests().len(),
        sent,
        "nothing reached a vendor"
    );
    assert_eq!(stack.get(&ada(), &conn.id).await, Ok(conn.clone()));
    assert!(matches!(
        stack.outcome(&ada(), &session.id).await,
        Ok(SessionOutcome::Pending)
    ));
    let row = rows::connection(&stack.pool, &conn.id).await.expect("row");
    assert_eq!(row.user_id, ada().to_string());
    stack.finish().await;
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn the_audit_row_names_the_tokens_agent_routine_and_id(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    let stack = stack(pool_opts, connect).await;
    let (mode, conn) = connected(&stack, "oauth_code").await;
    let (agent, routine) = (uuid::Uuid::from_u128(0xa6e7), uuid::Uuid::from_u128(0x7017));
    let (token, jti) = stack.agent_token(&ada(), agent, routine);

    let (_, path) = identify_request(&mode);
    let reply = stack
        .private(Stack::proxy_request(&conn.id, get(&path), &token))
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());

    let audit = rows::audit(&stack.pool).await;
    let last = audit.last().expect("the call was audited");
    assert_eq!(last.user, ada());
    assert_eq!(last.connection, conn.id);
    assert_eq!(
        (last.agent_id, last.routine_id, last.token_id),
        (Some(agent), Some(routine), Some(jti))
    );
    stack.finish().await;
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn the_callers_macro_token_never_reaches_a_vendor(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    let stack = stack(pool_opts, connect).await;
    let (mode, conn) = connected(&stack, "oauth_code").await;
    let token = stack.token(&ada());
    stack.canaries.register(&token);
    let sent = stack.vendor.requests().len();

    let (_, path) = identify_request(&mode);
    let reply = stack
        .private(Stack::proxy_request(&conn.id, get(&path), &token))
        .await;
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());

    let seen = stack.vendor.requests();
    assert_eq!(seen.len(), sent + 1, "one request reached the vendor");
    let req = &seen[sent];
    assert!(
        req.headers
            .get_all(http::header::AUTHORIZATION)
            .iter()
            .count()
            <= 1,
        "one Authorization header at most, the provider's"
    );
    stack.canaries.assert_absent(
        "what the vendor saw",
        &format!(
            "{} {} {:?} {}",
            req.method,
            req.url,
            req.headers,
            String::from_utf8_lossy(&req.body)
        ),
    );
    stack.finish().await;
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn a_vendors_own_connector_error_header_is_stripped(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    let stack = stack(pool_opts, connect).await;
    let (mode, conn) = connected(&stack, "oauth_code").await;
    stack
        .wire
        .add_response_header("connector-error", "needs_reauth");

    let reply = stack
        .call_api(&ada(), &conn.id, &mode)
        .await
        .unwrap_or_else(|e| panic!("the vendor's header read as the service's error: {e:?}"));
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.header("connector-error"), None, "{:?}", reply.headers);
    assert_eq!(
        stack.get(&ada(), &conn.id).await.map(|c| c.status),
        Ok(Status::Active)
    );
    stack.finish().await;
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn a_streamed_body_passes_through_the_edge_chunk_by_chunk(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    let stack = stack(pool_opts, connect).await;
    let (mode, conn) = connected(&stack, "oauth_code").await;
    let controls = stack.vendor.controls(&mode.profile.name);

    controls.stream(StreamMode::Chunks(64));
    let reply = stack
        .call(&ada(), &conn.id, get("/v1/stream?size=4096"))
        .await
        .expect("call");
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.body.len(), 4096);
    assert_eq!(
        reply.frames,
        4096 / 64,
        "every vendor chunk is its own frame"
    );

    // A body that never comes: the head is answered anyway.
    controls.stream(StreamMode::Stall);
    let token = stack.token(&ada());
    let res = stack
        .private_raw(Stack::proxy_request(
            &conn.id,
            get("/v1/stream?size=16"),
            &token,
        ))
        .await;
    assert_eq!(res.status(), StatusCode::OK);
    let mut body = res.into_body();
    assert!(
        body.frame().now_or_never().is_none(),
        "the stalled body is still pending, not buffered"
    );
    controls.stream(StreamMode::Whole);
    stack.finish().await;
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn a_base_url_override_off_allowed_hosts_is_refused_with_nothing_sent(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    let stack = stack(pool_opts, connect).await;
    let (mode, conn) = connected(&stack, "oauth_pkce_rotating").await;
    let base_host = fixed_api_host(&mode).expect("a fixed base host");
    let allowed = api_def(&mode)
        .allowed_hosts
        .first()
        .expect("an allowed host")
        .clone();
    let (_, path) = identify_request(&mode);
    let sent = stack.vendor.requests().len();
    for uri in [
        format!("http://{base_host}{path}"),
        format!("https://{base_host}.evil.example{path}"),
        format!("https://evil.example{path}"),
        format!("https://{allowed}.evil.example{path}"),
        format!("https://sub.{allowed}{path}"),
        "https://api.notion.com/v1/users/me".to_owned(),
    ] {
        let res = stack.call(&ada(), &conn.id, get(&uri)).await;
        assert!(
            res.as_ref().is_err_and(|e| e.is(400, "invalid")),
            "{uri}: {res:?}"
        );
    }
    assert_eq!(stack.vendor.requests().len(), sent, "nothing was sent");

    // The base host written out goes under the base URL, as the path would.
    let uri = format!("https://{base_host}{path}");
    let reply = stack.call(&ada(), &conn.id, get(&uri)).await.expect("call");
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    let seen = &stack.vendor.requests()[sent..];
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].url.host_str(), Some(base_host.as_str()));
    let sent = stack.vendor.requests().len();

    // An allowed host is reached, at exactly the path named.
    let uri = format!("https://{allowed}/gmail/v1/users/me/messages?q=x");
    let reply = stack.call(&ada(), &conn.id, get(&uri)).await.expect("call");
    assert_eq!(reply.status, StatusCode::OK, "{}", reply.text());
    let seen = &stack.vendor.requests()[sent..];
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].url.as_str(), uri);
    assert!(stack.vendor.strays().is_empty());
    stack.finish().await;
}

/// The URL golden for `origin`: `fixtures/urls/<host>/<file>` in the
/// testkit, without its final newline.
fn golden(origin: &str, file: &str) -> String {
    let host = Url::parse(origin)
        .expect("origin")
        .host_str()
        .expect("host")
        .to_owned();
    let path = format!(
        "{}/../../connector/connector_testkit/fixtures/urls/{host}/{file}",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.strip_suffix('\n').unwrap_or(&text).to_owned()
}

async fn document(stack: &Stack, origin: &str) -> connector_e2e::Reply {
    let url = Url::parse(&format!("{origin}/v1/oauth/client-metadata.json")).expect("url");
    stack.public(browser::get(&url)).await
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn the_client_metadata_document_on_each_host_is_the_golden_byte_for_byte(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    // Production, then dev with its legacy alias, on one database.
    let prod = Stack::new(
        pool_opts.clone(),
        connect.clone(),
        SEED,
        PROD_ORIGIN,
        vec![modes::mcp_cimd()],
    )
    .await;
    let dev = Stack::with_aliases(
        pool_opts,
        connect,
        SEED,
        DEV_ORIGIN,
        &[(LEGACY_DEV_ORIGIN, &[])],
        vec![modes::mcp_cimd()],
    )
    .await;
    for (stack, origin) in [
        (&prod, PROD_ORIGIN),
        (&dev, DEV_ORIGIN),
        (&dev, LEGACY_DEV_ORIGIN),
    ] {
        let reply = document(stack, origin).await;
        assert_eq!(reply.status, StatusCode::OK, "{origin}: {}", reply.text());
        assert_eq!(
            reply.header("content-type"),
            Some("application/json"),
            "{origin}"
        );
        assert_eq!(
            reply.text(),
            golden(origin, "client-metadata.json"),
            "{origin}"
        );
        let doc: serde_json::Value = serde_json::from_slice(&reply.body).expect("JSON");
        assert_eq!(
            doc["client_id"],
            golden(origin, "client_id.txt"),
            "{origin}"
        );
    }
    // A host the deployment doesn't serve gets no document.
    let reply = document(&prod, DEV_ORIGIN).await;
    assert!(
        reply.error().is_some_and(|e| e.is(404, "not_found")),
        "{} {}",
        reply.status,
        reply.text()
    );
    prod.finish().await;
    dev.finish().await;
}

#[sqlx::test(migrator = "connector_outbound::postgres::MIGRATOR")]
async fn an_mcp_server_fetches_the_service_document_through_the_public_router(
    pool_opts: PgPoolOptions,
    connect: PgConnectOptions,
) {
    let stack = Stack::new(
        pool_opts,
        connect,
        SEED,
        PROD_ORIGIN,
        vec![modes::mcp_cimd()],
    )
    .await;
    let mode = stack.mode("mcp_cimd").clone();
    let conn = stack.connect_ok(&ada(), &mode, "alice").await;
    let stats = stack.vendor.stats(&mode.profile.name);
    assert_eq!(stats.metadata_fetches, 1, "the vendor read the document");
    assert_eq!(
        stats.registrations, 0,
        "a CIMD server needs no registration"
    );
    let row = rows::connection(&stack.pool, &conn.id).await.expect("row");
    assert_eq!(
        row.client_id.as_deref(),
        Some(stack.client_metadata_url().as_str()),
        "the grant's client is the document's URL"
    );
    stack.finish().await;
}
