use super::*;
use code_execution_environment_core::testing::{RunScript, ScriptedEnvironment};
use code_execution_environment_core::*;
use std::collections::BTreeMap;
use std::time::Duration;

fn endpoints(storage: &str) -> Endpoints {
    Endpoints {
        hosts: BTreeMap::from([("storage".to_owned(), storage.to_owned())]),
        web_app_url: "https://app.example".to_owned(),
    }
}

fn request(endpoints: Endpoints) -> RunRequest {
    RunRequest {
        run_id: uuid::Uuid::now_v7(),
        program: Program {
            source: "export async function main() { return 1 }".to_owned(),
            module: None,
            approved_methods: None,
        },
        context: RunContext {
            token: RunToken::new("token"),
            session_id: None,
            execution_id: None,
            endpoints,
            unattended: None,
        },
        limits: RunLimits {
            deadline: Duration::from_secs(30),
            max_frame_bytes: 1024,
            max_output_bytes: 1024,
            max_result_bytes: 1024,
            max_calls_per_operation: 10,
            max_cpu: None,
            priority: Priority::Attended,
            module: ModuleLimits {
                max_value_bytes: 1024,
                max_calls: 10,
                max_requests: 10,
                max_response_bytes: 1024,
                max_total_response_bytes: 1024,
                request_timeout: Duration::from_secs(1),
            },
        },
    }
}

#[tokio::test]
async fn only_the_services_own_endpoints_run() {
    let scripted = Arc::new(ScriptedEnvironment::new());
    scripted.push_run(RunScript::succeeds(serde_json::json!(1)));
    let guard = EndpointGuard::new(scripted.clone(), endpoints("https://storage.example"));
    let refused = guard
        .run(
            request(endpoints("http://169.254.169.254")),
            CancellationToken::new(),
        )
        .await;
    assert!(matches!(refused, Err(StartError::InvalidRequest(_))));
    assert!(
        scripted.run_requests().is_empty(),
        "never reached the environment"
    );
    assert!(
        guard
            .run(
                request(endpoints("https://storage.example")),
                CancellationToken::new()
            )
            .await
            .is_ok()
    );
}

fn hosts(hosts: &[(&str, &str)], web_app_url: &str) -> Endpoints {
    Endpoints {
        hosts: hosts
            .iter()
            .map(|(host, url)| ((*host).to_owned(), (*url).to_owned()))
            .collect(),
        web_app_url: web_app_url.to_owned(),
    }
}

/// The harness and the service deploy separately: a harness one host behind
/// still runs, while a host the service doesn't know, a different URL for
/// one it does, or a different web app origin never reaches the sandbox.
#[tokio::test]
async fn a_harness_one_host_behind_runs_but_unknown_or_changed_hosts_are_refused() {
    let service = hosts(
        &[
            ("storage", "https://storage.example"),
            ("email", "https://email.example"),
        ],
        "https://app.example",
    );
    let scripted = Arc::new(ScriptedEnvironment::new());
    let guard = EndpointGuard::new(scripted.clone(), service.clone());

    assert_eq!(guard.compare(&service), Comparison::Equal);
    let one_fewer = hosts(
        &[("storage", "https://storage.example")],
        "https://app.example",
    );
    assert_eq!(guard.compare(&one_fewer), Comparison::Subset);
    for foreign in [
        // One host more than the service knows.
        hosts(
            &[
                ("storage", "https://storage.example"),
                ("email", "https://email.example"),
                ("calendar", "https://calendar.example"),
            ],
            "https://app.example",
        ),
        // A known host pointed elsewhere.
        hosts(
            &[("storage", "http://169.254.169.254")],
            "https://app.example",
        ),
        // A different web app origin.
        hosts(
            &[("storage", "https://storage.example")],
            "https://evil.example",
        ),
    ] {
        assert_eq!(guard.compare(&foreign), Comparison::Foreign, "{foreign:?}");
        let refused = guard.run(request(foreign), CancellationToken::new()).await;
        assert!(matches!(refused, Err(StartError::InvalidRequest(_))));
    }
    assert!(scripted.run_requests().is_empty(), "nothing foreign ran");

    scripted.push_run(RunScript::succeeds(serde_json::json!(1)));
    assert!(
        guard
            .run(request(one_fewer), CancellationToken::new())
            .await
            .is_ok()
    );
    assert_eq!(scripted.run_requests().len(), 1);
}
