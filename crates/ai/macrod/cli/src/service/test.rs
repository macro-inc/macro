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
    let harness = config.harness.as_ref().expect("configured harness");
    assert_eq!(harness.command, "hermes");
    assert_eq!(harness.args, ["acp"]);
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
    assert_eq!(config.harness.as_ref().expect("harness").command, "hermes");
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

#[tokio::test]
async fn system_service_mode_exits_cleanly_when_config_missing_or_unpaired() {
    let directory = tempfile::tempdir().expect("temp dir");
    let missing_path = directory.path().join("macrod.toml");

    // Missing config under `--ignore-stdin-eof` exits cleanly (status 0) so
    // launchd / systemd / Task Scheduler do not crash-loop before pairing.
    run(ServiceOptions {
        ignore_stdin_eof: true,
        config: Some(missing_path.clone()),
        profile: None,
        agent: None,
        workspace: None,
    })
    .await
    .expect("missing config under ignore_stdin_eof must exit Ok(())");

    // Unpaired config also exits cleanly without taking a long-lived lock.
    std::fs::write(
        &missing_path,
        format!(
            "[workspace]\npath = \"{}\"\n",
            directory.path().display().to_string().replace('\\', "\\\\")
        ),
    )
    .expect("write unpaired config");
    run(ServiceOptions {
        ignore_stdin_eof: true,
        config: Some(missing_path),
        profile: None,
        agent: None,
        workspace: None,
    })
    .await
    .expect("unpaired config under ignore_stdin_eof must exit Ok(())");
}

mod wait_for_claim {
    use std::time::Duration;

    use pairing_id::PairingId;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::super::wait_for_claim;
    use crate::clients::pairing::{ClaimStatus, PairingClient};
    use crate::config::MacroApi;

    const PAIRING: &str = "00000000-0000-0000-0000-00000000000a";
    const POLL: Duration = Duration::from_millis(5);

    fn pairing_id() -> PairingId {
        PAIRING.parse().expect("a valid pairing id")
    }

    fn client(storage_url: String) -> PairingClient {
        PairingClient::for_macro_api(&MacroApi {
            storage_url,
            ..MacroApi::default()
        })
    }

    fn in_a_minute() -> chrono::DateTime<chrono::Utc> {
        chrono::Utc::now() + chrono::Duration::minutes(1)
    }

    fn claimed() -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "harness": {
                "id": harness_id::HarnessId::TEST_A.to_string(),
                "name": "test-machine",
                "kind": "macrod",
                "owner": { "type": "user", "user_id": "macro|owner@example.com" },
                "shared_team_ids": [],
                "allow_permission_bypass": false,
                "created_by": "macro|owner@example.com",
                "created_at": "2026-12-01T00:00:00Z",
                "updated_at": "2026-12-01T00:00:00Z",
                "connected": false,
                "last_connected_at": null
            },
            "token": "mhns_claimed_secret_token"
        }))
    }

    async fn claim_answers(server: &MockServer, first: ResponseTemplate) {
        let claim = format!("/harness-pairings/{PAIRING}/claim");
        Mock::given(method("POST"))
            .and(path(claim.as_str()))
            .respond_with(first)
            .up_to_n_times(1)
            .expect(1)
            .mount(server)
            .await;
        Mock::given(method("POST"))
            .and(path(claim.as_str()))
            .respond_with(claimed())
            .mount(server)
            .await;
    }

    #[tokio::test]
    async fn a_failed_poll_keeps_waiting_and_the_next_claim_pairs() {
        let server = MockServer::start().await;
        claim_answers(&server, ResponseTemplate::new(503)).await;

        let credentials = wait_for_claim(
            &client(server.uri()),
            pairing_id(),
            "mhds_secret",
            in_a_minute(),
            POLL,
        )
        .await
        .expect("a 503 does not end the pairing");

        assert_eq!(credentials.harness_id, harness_id::HarnessId::TEST_A);
        assert_eq!(credentials.token, "mhns_claimed_secret_token");
        server.verify().await;
    }

    #[tokio::test]
    async fn a_refused_poll_ends_the_pairing() {
        let server = MockServer::start().await;
        claim_answers(&server, ResponseTemplate::new(403)).await;

        let error = wait_for_claim(
            &client(server.uri()),
            pairing_id(),
            "mhds_secret",
            in_a_minute(),
            POLL,
        )
        .await
        .expect_err("a 4xx ends the pairing");

        assert!(error.to_string().contains("refused"), "{error}");
    }

    #[tokio::test]
    async fn an_unreachable_service_is_unavailable_not_an_error() {
        // Nothing listens on the discard port.
        let status = client("http://127.0.0.1:9".to_owned())
            .claim(pairing_id(), "mhds_secret")
            .await
            .expect("a transport error is not fatal");

        assert!(matches!(status, ClaimStatus::Unavailable(_)), "{status:?}");
    }

    #[tokio::test]
    async fn an_unanswered_poll_still_stops_at_expiry() {
        let error = wait_for_claim(
            &client("http://127.0.0.1:9".to_owned()),
            pairing_id(),
            "mhds_secret",
            chrono::Utc::now() + chrono::Duration::milliseconds(50),
            POLL,
        )
        .await
        .expect_err("the code expires");

        assert!(error.to_string().contains("expired"), "{error}");
    }
}
