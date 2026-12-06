use std::time::Duration;

use connect_registry::all_apps;
use connect_store::test_support::TestDatabase;
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use crate::config::{Config, ConnectEnv, uses_own_app};

/// A local-key config with dummy credentials for every own-app app.
fn config(port: u16) -> Config {
    let apps = all_apps().unwrap();
    let credentials: serde_json::Map<String, Value> = apps
        .iter()
        .filter(|app| uses_own_app(app))
        .map(|app| {
            (
                app.id.as_str().to_owned(),
                json!({"client_id": "test-id", "client_secret": "test-secret"}),
            )
        })
        .collect();
    let env: ConnectEnv = serde_json::from_value(json!({
        "CONNECT_PUBLIC_URL": format!("http://127.0.0.1:{port}/"),
        "DATABASE_URL": "unused: serve takes the pool",
        "CONNECT_LOCAL_WRAPPING_KEY": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=",
        "CONNECT_OWN_APP_CREDENTIALS": Value::Object(credentials).to_string(),
    }))
    .unwrap();
    Config::from_env(env, apps, |_| None).ok().unwrap()
}

#[tokio::test]
async fn serve_stops_when_shutdown_is_requested() {
    let database = TestDatabase::new().await;
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let config = config(port);
    let shutdown = CancellationToken::new();
    let server = tokio::spawn({
        let pool = database.pool().clone();
        let shutdown = shutdown.clone();
        async move { super::serve(&config, pool, listener, shutdown).await }
    });

    // The listener queues the connection until `serve` accepts it.
    let client = reqwest::Client::new();
    let health = client
        .get(format!("http://127.0.0.1:{port}/health"))
        .send()
        .await
        .unwrap();
    assert_eq!(health.status(), reqwest::StatusCode::OK);
    drop(client);

    shutdown.cancel();
    let served = tokio::time::timeout(Duration::from_secs(10), server)
        .await
        .expect("serve should stop soon after shutdown")
        .unwrap();
    assert!(served.is_ok());
}
