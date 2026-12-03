//! Every way a read fails: the connection lookup, the call through it,
//! Autodesk's refusals and outages past the transport's retries, malformed
//! answers, and pages or folders that would never end.

use super::*;
use connectors::{ApiHandle, ApiRequest, ConnectorId, ConnectorsError};

/// Read the synthetic account with the first answers replaced by `first`.
async fn read_after(first: Vec<ApiResponse>) -> (FakeConnectors, Result<Read, FusionError>) {
    let fake = FakeConnectors::new()
        .with_connect_app(AUTODESK_APP, true)
        .with_macro_connect_enabled(&user())
        .with_connection(
            &user(),
            FakeConnection::app(AUTODESK_APP)
                .answering_in_turn(first)
                .answering_with(serving(DEFAULT_API_BASE, account())),
        );
    let read = api(&fake, aps()).read(&user(), &|_| {}).await;
    (fake, read)
}

/// Read the synthetic account with some routes' answers replaced.
async fn read_with(
    changes: impl IntoIterator<Item = (String, String)>,
) -> (FakeConnectors, Result<Read, FusionError>) {
    let mut routes = account();
    routes.extend(changes);
    let fake = through_connect(serving(DEFAULT_API_BASE, routes));
    let read = api(&fake, aps()).read(&user(), &|_| {}).await;
    (fake, read)
}

#[tokio::test]
async fn a_user_without_autodesk_is_not_connected() {
    let fake = FakeConnectors::new().with_connect_app(AUTODESK_APP, true);

    let read = api(&fake, aps()).read(&user(), &|_| {}).await;

    assert_eq!(read.err(), Some(FusionError::NotConnected));
    assert!(fake.api_calls().is_empty());
}

#[tokio::test]
async fn a_connection_lookup_that_fails_is_transport() {
    let fake =
        through_connect(serving(DEFAULT_API_BASE, account())).with_connections_unreachable(&user());
    let fusion = api(&fake, aps());

    assert_eq!(
        fusion.read(&user(), &|_| {}).await.err(),
        Some(FusionError::Transport)
    );
    assert_eq!(fusion.connected(&user()).await, Err(FusionError::Transport));
    assert!(fake.api_calls().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_grant_that_stopped_working_is_not_connected() {
    let fake = FakeConnectors::new()
        .with_connect_app(AUTODESK_APP, true)
        .with_macro_connect_enabled(&user())
        .with_connection(&user(), FakeConnection::app(AUTODESK_APP).needs_reauth());

    let read = api(&fake, aps()).read(&user(), &|_| {}).await;

    assert_eq!(read.err(), Some(FusionError::NotConnected));
}

/// The connectors services, with every call through a connection failing
/// as a timed-out or dropped proxy call does.
struct CallsFail(Connectors);

impl ApiConnectionsService for CallsFail {
    async fn connection(
        &self,
        user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> connectors::Result<Option<ApiHandle>> {
        self.0.connection(user, app).await
    }

    async fn holders(&self, app: &ConnectorId) -> connectors::Result<Vec<ApiHandle>> {
        self.0.holders(app).await
    }

    async fn call(&self, _: &ApiHandle, _: ApiRequest) -> connectors::Result<ApiResponse> {
        Err(ConnectorsError::EmptyName)
    }
}

#[tokio::test(start_paused = true)]
async fn a_call_that_keeps_failing_is_transport_after_the_retries() {
    let fake = through_connect(serving(DEFAULT_API_BASE, account()));
    let fusion = FusionApi::with_interval(
        Arc::new(CallsFail(fake.build())),
        aps(),
        Arc::new(NoDownloads),
        Duration::ZERO,
    );

    let read = fusion.read(&user(), &|_| {}).await;

    assert_eq!(read.err(), Some(FusionError::Transport));
}

#[tokio::test(start_paused = true)]
async fn refusals_map_to_what_the_user_can_do() {
    for (status, expected) in [
        (StatusCode::UNAUTHORIZED, FusionError::NeedsReauth),
        (StatusCode::FORBIDDEN, FusionError::Forbidden),
        (StatusCode::NOT_FOUND, FusionError::NotFound),
        (
            StatusCode::BAD_REQUEST,
            FusionError::Upstream { status: 400 },
        ),
    ] {
        let (fake, read) = read_after(vec![answer(status, ERROR)]).await;

        assert_eq!(read.err(), Some(expected), "{status}");
        // A refusal is not retried.
        assert_eq!(fake.api_calls().len(), 1, "{status}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_that_outlasts_the_retries_is_rate_limited() {
    let limited = answer(StatusCode::TOO_MANY_REQUESTS, ERROR);
    let (fake, read) = read_after(vec![limited; 5]).await;

    assert_eq!(read.err(), Some(FusionError::RateLimited));
    assert_eq!(fake.api_calls().len(), 5);
}

#[tokio::test(start_paused = true)]
async fn a_rate_limit_that_lifts_is_waited_out() {
    let mut limited = answer(StatusCode::TOO_MANY_REQUESTS, ERROR);
    limited.headers.insert(
        http::header::RETRY_AFTER,
        http::HeaderValue::from_static("30"),
    );
    let started = tokio::time::Instant::now();

    let (fake, read) = read_after(vec![limited]).await;

    assert_eq!(read.unwrap().inventory.files.len(), 5);
    assert_eq!(fake.api_calls().len(), 11);
    assert!(started.elapsed() >= Duration::from_secs(30));
}

#[tokio::test(start_paused = true)]
async fn server_errors_that_outlast_the_retries_are_unavailable() {
    let failing = answer(StatusCode::BAD_GATEWAY, "<html>sentinel</html>");
    let (fake, read) = read_after(vec![failing; 5]).await;

    assert_eq!(read.err(), Some(FusionError::Unavailable { status: 502 }));
    assert_eq!(fake.api_calls().len(), 5);
}

#[tokio::test(start_paused = true)]
async fn an_answer_that_is_not_the_documented_shape_is_decode() {
    for body in [
        "<html>sentinel</html>",
        "",
        "{}",
        r#"{"data": "sentinel"}"#,
        r#"{"data": [{"type": "hubs"}]}"#,
        r#"{"data": [{"type": "hubs", "id": "a.h", "attributes": {"hidden": "sentinel"}}]}"#,
    ] {
        let (_, read) = read_after(vec![ok(body)]).await;
        let error = read.err().unwrap();

        assert!(matches!(error, FusionError::Decode(_)), "{body}: {error:?}");
        for shown in [error.to_string(), format!("{error:?}")] {
            assert!(!shown.contains("sentinel"), "{shown}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_next_link_to_another_host_is_never_followed() {
    let elsewhere = PROJECTS_PAGE_1.replace(
        "\"/project/v1/hubs/a.c3ludGhldGljLWh1Yi0x/projects?page%5Bnumber%5D=1",
        "\"https://elsewhere.example/project/v1/hubs/a.c3ludGhldGljLWh1Yi0x/projects?page%5Bnumber%5D=1",
    );
    let (fake, read) = read_with([(format!("/project/v1/hubs/{HUB}/projects"), elsewhere)]).await;

    assert!(matches!(read.err(), Some(FusionError::Decode(_))));
    assert!(
        fake.api_calls()
            .iter()
            .all(|call| !call.url.contains("elsewhere"))
    );
}

#[tokio::test(start_paused = true)]
async fn a_projects_page_linking_back_is_refused() {
    // The second page links back to itself.
    let looping = PROJECTS_PAGE_2.replace(
        "\"prev\"",
        "\"next\": { \"href\": \"/project/v1/hubs/a.c3ludGhldGljLWh1Yi0x/projects?page%5Bnumber%5D=1&page%5Blimit%5D=1\" },\n    \"prev\"",
    );
    let (fake, read) = read_with([(
        format!("/project/v1/hubs/{HUB}/projects?page%5Bnumber%5D=1&page%5Blimit%5D=1"),
        looping,
    )])
    .await;

    assert_eq!(
        read.err(),
        Some(FusionError::Decode(
            "Autodesk's projects answer links to a page already read"
        ))
    );
    assert_eq!(fake.api_calls().len(), 3);
}

#[tokio::test(start_paused = true)]
async fn a_contents_answer_that_ignores_its_page_is_refused() {
    // Page 1 answers page 0 again, next link and all.
    let (fake, read) =
        read_with([(contents(PROJECT_1, TOP, 1), CONTENTS_TOP_PAGE_0.to_owned())]).await;

    assert_eq!(
        read.err(),
        Some(FusionError::Decode(
            "Autodesk's folder contents answer repeated a page already read"
        ))
    );
    assert!(
        !fake
            .api_calls()
            .iter()
            .any(|call| call.url.contains("page%5Bnumber%5D=2"))
    );
}

#[tokio::test(start_paused = true)]
async fn an_empty_page_that_links_on_is_refused() {
    let empty = r#"{"data": [], "links": {"next": {"href": "/data/v1/projects/x/folders/y/contents?page%5Bnumber%5D=1"}}}"#;
    let (_, read) = read_with([(contents(PROJECT_1, DEEP, 0), empty.to_owned())]).await;

    assert_eq!(
        read.err(),
        Some(FusionError::Decode(
            "Autodesk's folder contents answer repeated a page already read"
        ))
    );
}

#[tokio::test(start_paused = true)]
async fn a_folder_that_contains_its_ancestor_is_refused() {
    // The deepest folder lists the top folder again.
    let looping = CONTENTS_TOP_PAGE_1.replace(SIBLING, TOP);
    let (fake, read) = read_with([(contents(PROJECT_1, DEEP, 0), looping)]).await;

    assert_eq!(
        read.err(),
        Some(FusionError::Decode(
            "Autodesk listed a folder twice in one tree"
        ))
    );
    assert!(fake.api_calls().len() < 20);
}
