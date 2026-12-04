use super::*;
use harness_id::HarnessId;

#[tokio::test]
async fn closing_stdin_stops_an_embedded_service() {
    use std::future::Future as _;
    use std::task::Poll;

    let (reader, writer) = tokio::io::duplex(1);
    drop(writer);
    let closed = stdin_closed(reader, false);
    tokio::pin!(closed);

    let state = std::future::poll_fn(|cx| Poll::Ready(closed.as_mut().poll(cx))).await;
    assert!(state.is_ready());
}

#[tokio::test]
async fn closing_stdin_does_not_stop_a_managed_system_service() {
    use std::future::Future as _;
    use std::task::Poll;

    let (reader, writer) = tokio::io::duplex(1);
    drop(writer);
    let closed = stdin_closed(reader, true);
    tokio::pin!(closed);

    let state = std::future::poll_fn(|cx| Poll::Ready(closed.as_mut().poll(cx))).await;
    assert!(state.is_pending());
}

#[test]
fn creates_a_config_from_setup_flags() {
    let directory = tempfile::tempdir().expect("temp dir");
    // Neither the config directory nor the workspace exist yet; setup
    // creates both.
    let path = directory.path().join("state").join("macrod.toml");
    let workspace = directory.path().join("workspace");
    let agent = agent_catalog::custom("hermes acp").expect("custom agent");

    configure(
        &path,
        &ServiceOptions {
            ignore_stdin_eof: false,
            config: None,
            profile: None,
            agent: Some("custom".to_owned()),
            workspace: Some(workspace.clone()),
        },
        Some(agent),
    )
    .expect("configure");

    let config = Config::load(&path).expect("load created config");
    assert_eq!(config.harness.command, "hermes");
    assert_eq!(config.harness.args, ["acp"]);
    assert_eq!(config.workspace.path, workspace);
    assert!(workspace.is_dir());
    assert!(config.credentials.is_none());
}

#[test]
fn reconfigures_without_dropping_credentials() {
    let directory = tempfile::tempdir().expect("temp dir");
    let path = directory.path().join("macrod.toml");
    let workspace = directory.path().join("workspace");
    let agent = agent_catalog::custom("hermes acp").expect("custom agent");
    configure(
        &path,
        &ServiceOptions {
            ignore_stdin_eof: false,
            config: None,
            profile: None,
            agent: Some("custom".to_owned()),
            workspace: Some(workspace),
        },
        Some(agent),
    )
    .expect("configure");

    let credentials = HarnessCredentials {
        harness_id: HarnessId::TEST_A,
        token: "mhns_test_secret".to_owned(),
        pairing_id: None,
    };
    ConfigForm::load(&path)
        .expect("load form")
        .persist_credentials(&credentials)
        .expect("persist credentials");

    let moved = directory.path().join("elsewhere");
    configure(
        &path,
        &ServiceOptions {
            ignore_stdin_eof: false,
            config: None,
            profile: None,
            agent: None,
            workspace: Some(moved.clone()),
        },
        None,
    )
    .expect("reconfigure");

    let config = Config::load(&path).expect("load edited config");
    assert_eq!(config.credentials, Some(credentials));
    assert_eq!(config.workspace.path, moved);
    // Untouched settings survive the edit.
    assert_eq!(config.harness.command, "hermes");
}

#[test]
fn reconfiguring_drops_settings_older_releases_wrote() {
    let directory = tempfile::tempdir().expect("temp dir");
    let path = directory.path().join("macrod.toml");
    let workspace = directory.path().join("workspace");
    std::fs::write(
        &path,
        format!(
            r#"[identity]
name = "laptop"
allow_permission_bypass = true

[server]
port = 8080

[credentials]
harness_id = "{harness_id}"
token = "mhns_test_secret"
scope = "personal"

[harness]
command = "hermes"
args = ["acp"]

[workspace]
path = "{workspace}"
"#,
            harness_id = HarnessId::TEST_A,
            workspace = workspace.display(),
        ),
    )
    .expect("write old config");
    assert!(Config::load(&path).is_err());

    configure(
        &path,
        &ServiceOptions {
            ignore_stdin_eof: false,
            config: None,
            profile: None,
            agent: Some("custom".to_owned()),
            workspace: Some(workspace.clone()),
        },
        Some(agent_catalog::custom("hermes acp").expect("custom agent")),
    )
    .expect("reconfigure an old config");

    let config = Config::load(&path).expect("load migrated config");
    assert_eq!(
        config.credentials,
        Some(HarnessCredentials {
            harness_id: HarnessId::TEST_A,
            token: "mhns_test_secret".to_owned(),
            pairing_id: None,
        })
    );
    assert_eq!(config.workspace.path, workspace);
}

#[test]
fn creating_a_config_requires_an_agent() {
    let directory = tempfile::tempdir().expect("temp dir");
    let path = directory.path().join("macrod.toml");
    let error = configure(
        &path,
        &ServiceOptions {
            ignore_stdin_eof: false,
            config: None,
            profile: None,
            agent: None,
            workspace: Some(directory.path().to_owned()),
        },
        None,
    )
    .expect_err("creation without an agent must fail");
    assert!(format!("{error}").contains("--agent"));
}

#[test]
fn fatal_root_message_keeps_the_root_line() {
    assert_eq!(
        fatal_root_message("\n ● the pairing code expired\n ╰ crates/x.rs:1\n"),
        "the pairing code expired"
    );
    assert_eq!(fatal_root_message("plain failure"), "plain failure");
}

#[tokio::test(start_paused = true)]
async fn a_refusal_shorter_than_the_limit_does_not_count_as_removed() {
    let (refused, receiver) = watch::channel(None);
    let waiting = refused_for(receiver, CREDENTIAL_REFUSED_FOR_GOOD, None);
    tokio::pin!(waiting);

    refused.send_replace(Some(Instant::now()));
    tokio::time::advance(Duration::from_secs(59)).await;
    assert!(futures::poll!(&mut waiting).is_pending());

    // The service took the credential again: the clock starts over.
    refused.send_replace(None);
    tokio::time::advance(Duration::from_secs(5)).await;
    assert!(futures::poll!(&mut waiting).is_pending());
    refused.send_replace(Some(Instant::now()));
    tokio::time::advance(Duration::from_secs(59)).await;
    assert!(futures::poll!(&mut waiting).is_pending());

    tokio::time::advance(Duration::from_secs(1)).await;
    assert!(futures::poll!(&mut waiting).is_ready());
}

/// Answers the bound-agent list: 401 to the removed harness's token, and an
/// empty list to the new one's, saying it was asked on `new_token_used`.
struct BoundAgentsByToken {
    new_token_used: tokio::sync::mpsc::UnboundedSender<()>,
}

impl wiremock::Respond for BoundAgentsByToken {
    fn respond(&self, request: &wiremock::Request) -> wiremock::ResponseTemplate {
        let token = request
            .headers
            .get("x-macro-harness-token")
            .and_then(|token| token.to_str().ok());
        if token != Some("mhns_new_secret") {
            return wiremock::ResponseTemplate::new(401);
        }
        let _ = self.new_token_used.send(());
        wiremock::ResponseTemplate::new(200).set_body_raw("[]", "application/json")
    }
}

#[tokio::test]
async fn a_removed_machine_forgets_its_credential_and_pairs_again() {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let storage = MockServer::start().await;
    let (new_token_used, mut serving_new_harness) = tokio::sync::mpsc::unbounded_channel();
    Mock::given(path("/harnesses/me/agents"))
        .respond_with(BoundAgentsByToken { new_token_used })
        .mount(&storage)
        .await;
    Mock::given(method("POST"))
        .and(path("/harness-pairings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "pairing_id": "00000000-0000-0000-0000-00000000000b",
            "code": "ABCD-EFGH",
            "device_secret": "mhds_secret",
            "expires_at": "2999-01-01T00:00:00Z",
            "poll_interval_seconds": 1,
        })))
        .expect(1)
        .mount(&storage)
        .await;
    Mock::given(method("POST"))
        .and(path(
            "/harness-pairings/00000000-0000-0000-0000-00000000000b/claim",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "token": "mhns_new_secret",
            "harness": {
                "id": HarnessId::TEST_B,
                "kind": "macrod",
                "name": "desk",
                "owner": {"type": "user", "user_id": "macro|owner@example.com"},
                "created_by": "macro|owner@example.com",
                "created_at": "2026-11-01T00:00:00Z",
                "updated_at": "2026-11-01T00:00:00Z",
                "connected": false,
                "last_connected_at": null,
            },
        })))
        .expect(1)
        .mount(&storage)
        .await;

    let directory = tempfile::tempdir().expect("temp dir");
    let path = config_with_credential(directory.path(), &storage).await;
    let webhook_state = path.with_extension("webhook-state.json");
    let selection = ConfigSelection::resolve(Some(path.clone()), None).unwrap();

    let daemon = start(&selection)
        .await
        .expect("serve the stored credential");
    assert_eq!(daemon.harness_id(), HarnessId::TEST_A);
    let shutdown = std::pin::pin!(async move {
        serving_new_harness.recv().await;
    });
    tokio::time::timeout(
        Duration::from_secs(30),
        serve(&selection, daemon, shutdown, Duration::from_millis(100)),
    )
    .await
    .expect("the service paired again and served the new harness")
    .expect("serving ends cleanly on shutdown");

    let config = Config::load(&path).expect("load config");
    assert_eq!(
        config.credentials,
        Some(HarnessCredentials {
            harness_id: HarnessId::TEST_B,
            token: "mhns_new_secret".to_owned(),
            pairing_id: None,
        })
    );
    assert!(
        !webhook_state.exists(),
        "the removed harness's state is gone"
    );
    storage.verify().await;
}

#[tokio::test(start_paused = true)]
async fn a_kept_credential_is_checked_again_a_full_limit_later() {
    let since = Instant::now();
    let (_refused, receiver) = watch::channel(Some(since));
    tokio::time::advance(Duration::from_secs(70)).await;
    let waiting = refused_for(receiver, CREDENTIAL_REFUSED_FOR_GOOD, Some(Instant::now()));
    tokio::pin!(waiting);

    // The run is past the limit, but a check just kept the credential.
    assert!(futures::poll!(&mut waiting).is_pending());
    tokio::time::advance(Duration::from_secs(59)).await;
    assert!(futures::poll!(&mut waiting).is_pending());
    tokio::time::advance(Duration::from_secs(1)).await;
    assert!(futures::poll!(&mut waiting).is_ready());
}

/// Write a config serving `HarnessId::TEST_A` with the token
/// `mhns_removed_secret` against `storage`, and webhook state beside it.
async fn config_with_credential(
    directory: &std::path::Path,
    storage: &wiremock::MockServer,
) -> PathBuf {
    let path = directory.join("macrod.toml");
    // Nothing listens on the runtime gateway; the runtime keeps redialing.
    let gateway = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let api_url = format!("http://{}", gateway.local_addr().unwrap());
    drop(gateway);
    std::fs::write(
        &path,
        format!(
            r#"[macro]
api_url = "{api_url}"
storage_url = "{storage}"

[harness]
command = "python3"
args = ["-c", {acp}]

[workspace]
path = "{workspace}"

[credentials]
harness_id = "{removed}"
token = "mhns_removed_secret"
"#,
            storage = storage.uri(),
            acp = toml::Value::String(include_str!("../daemon/test_acp.py").to_owned()),
            workspace = directory.display(),
            removed = HarnessId::TEST_A,
        ),
    )
    .expect("write config");
    std::fs::write(path.with_extension("webhook-state.json"), "{}").expect("write webhook state");
    path
}

/// Answers the bound-agent list `first` once and `rest` after, saying on
/// `requests` each time it is asked.
struct BoundAgentsAnswers {
    first: u16,
    rest: u16,
    asked: std::sync::atomic::AtomicBool,
    requests: tokio::sync::mpsc::UnboundedSender<()>,
}

impl wiremock::Respond for BoundAgentsAnswers {
    fn respond(&self, _: &wiremock::Request) -> wiremock::ResponseTemplate {
        let _ = self.requests.send(());
        let asked_before = self.asked.swap(true, std::sync::atomic::Ordering::SeqCst);
        let status = if asked_before { self.rest } else { self.first };
        wiremock::ResponseTemplate::new(status)
    }
}

/// Serve a stored credential whose bound-agent reads are answered `first`,
/// then `rest`, with a 100 ms refusal limit, until they have been read three
/// times. The first read is at once; the next two are retries (250 ms on)
/// or checks (100 ms after a 401), so the limit has passed. Then the
/// credential and its webhook state must still be there, and nothing paired.
async fn serve_past_the_limit_and_keep_the_credential(first: u16, rest: u16) {
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    let storage = MockServer::start().await;
    let (requests, mut asked) = tokio::sync::mpsc::unbounded_channel();
    Mock::given(path("/harnesses/me/agents"))
        .respond_with(BoundAgentsAnswers {
            first,
            rest,
            asked: std::sync::atomic::AtomicBool::new(false),
            requests,
        })
        .mount(&storage)
        .await;
    Mock::given(method("POST"))
        .and(path("/harness-pairings"))
        .respond_with(ResponseTemplate::new(500))
        .expect(0)
        .mount(&storage)
        .await;

    let directory = tempfile::tempdir().expect("temp dir");
    let path = config_with_credential(directory.path(), &storage).await;
    let selection = ConfigSelection::resolve(Some(path.clone()), None).unwrap();

    let daemon = start(&selection)
        .await
        .expect("serve the stored credential");
    let shutdown = std::pin::pin!(async move {
        for _ in 0..3 {
            asked.recv().await;
        }
    });
    tokio::time::timeout(
        Duration::from_secs(30),
        serve(&selection, daemon, shutdown, Duration::from_millis(100)),
    )
    .await
    .expect("the bound agents were read three times")
    .expect("serving ends cleanly on shutdown");

    let config = Config::load(&path).expect("load config");
    assert_eq!(
        config.credentials,
        Some(HarnessCredentials {
            harness_id: HarnessId::TEST_A,
            token: "mhns_removed_secret".to_owned(),
            pairing_id: None,
        })
    );
    assert!(path.with_extension("webhook-state.json").exists());
    storage.verify().await;
}

#[tokio::test]
async fn a_refusal_followed_by_server_errors_keeps_the_credential() {
    serve_past_the_limit_and_keep_the_credential(401, 500).await;
}

#[tokio::test]
async fn a_forbidden_credential_is_kept() {
    serve_past_the_limit_and_keep_the_credential(403, 403).await;
}
