use super::*;
use feature_flags_core::Flag;
use serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

const TIMEOUT: Duration = Duration::from_secs(2);

fn loader(server: &MockServer) -> FlagPigFeatureFlags {
    FlagPigFeatureFlags::new(&server.uri(), TIMEOUT).unwrap()
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|alice@example.com").unwrap()
}

async fn serve_flags(server: &MockServer, body: Value) {
    server.reset().await;
    Mock::given(method("GET"))
        .and(path("/api/flags"))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

#[tokio::test]
async fn reads_every_flag_the_same_for_users_and_services() {
    let server = MockServer::start().await;
    serve_flags(&server, json!({"flags": {"on": true, "off": false}})).await;
    let flags = loader(&server);

    let user_snapshot = flags.load(&user()).await.unwrap();
    let service_snapshot = flags
        .load_service(ServiceContext::new("svc"))
        .await
        .unwrap();

    for snapshot in [user_snapshot, service_snapshot] {
        assert!(snapshot.is_enabled(Flag::undeclared("on")));
        assert_eq!(
            snapshot.get(Flag::undeclared("off")),
            Some(&FlagValue::Boolean(false))
        );
        assert_eq!(
            snapshot.get(Flag::undeclared("unknown")),
            None,
            "a key flagPig doesn't list is missing"
        );
    }
}

#[tokio::test]
async fn a_flip_shows_on_the_next_load() {
    let server = MockServer::start().await;
    let flags = loader(&server);
    serve_flags(&server, json!({"flags": {"enable-x": false}})).await;
    let before = flags.load(&user()).await.unwrap();

    serve_flags(&server, json!({"flags": {"enable-x": true}})).await;
    let after = flags.load(&user()).await.unwrap();

    assert!(
        !before.is_enabled(Flag::undeclared("enable-x")),
        "a snapshot keeps its answer"
    );
    assert!(after.is_enabled(Flag::undeclared("enable-x")));
}

#[tokio::test]
async fn a_server_error_or_bad_body_fails_the_load() {
    let server = MockServer::start().await;
    let flags = loader(&server);
    Mock::given(method("GET"))
        .and(path("/api/flags"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&server)
        .await;
    assert!(flags.load(&user()).await.is_err());

    serve_flags(&server, json!({"x": true})).await;
    assert!(flags.load(&user()).await.is_err(), "no `flags` field");
}

#[test]
fn rejects_bad_configuration() {
    assert!(FlagPigFeatureFlags::new("http://localhost:8486", TIMEOUT).is_ok());
    for origin in [
        "localhost:8486",
        "ftp://x",
        "http://x/path",
        "http://u:p@x",
        "http://x?q=1",
    ] {
        assert!(
            FlagPigFeatureFlags::new(origin, TIMEOUT).is_err(),
            "{origin}"
        );
    }
    assert!(FlagPigFeatureFlags::new("http://x", Duration::ZERO).is_err());
}
