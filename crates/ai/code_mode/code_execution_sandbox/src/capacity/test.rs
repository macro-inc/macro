use super::*;
use code_execution_environment_core::testing::{RunScript, ScriptedEnvironment};
use code_execution_environment_core::*;
use futures::StreamExt;
use std::collections::BTreeMap;
use std::time::Duration;

fn request() -> RunRequest {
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
            endpoints: Endpoints {
                hosts: BTreeMap::new(),
                web_app_url: "https://app.example".to_owned(),
            },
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
async fn a_run_past_the_cap_is_busy_until_a_stream_ends() {
    let scripted = Arc::new(ScriptedEnvironment::new());
    scripted.push_run(RunScript::UntilCancelled(Vec::new()));
    scripted.push_run(RunScript::succeeds(serde_json::json!(1)));
    let capacity = Capacity::new(scripted.clone(), 1, 1, 0);
    let first = capacity
        .run(request(), CancellationToken::new())
        .await
        .expect("first run starts");
    let refused = capacity.run(request(), CancellationToken::new()).await;
    assert!(matches!(refused, Err(StartError::Busy)));
    assert_eq!(capacity.runs_in_progress(1), 1);
    drop(first);
    let mut second = capacity
        .run(request(), CancellationToken::new())
        .await
        .expect("a slot is free again");
    assert!(matches!(second.next().await, Some(Frame::Finished(_))));
    assert_eq!(
        scripted.run_requests().len(),
        2,
        "the refused run never reached the environment"
    );
}

#[tokio::test]
async fn checks_past_running_and_queued_are_busy() {
    let scripted = Arc::new(ScriptedEnvironment::new());
    let capacity = Capacity::new(scripted, 1, 1, 0);
    let request = CheckRequest {
        files: Vec::new(),
        declarations: String::new(),
        imports: Default::default(),
    };
    // One running slot and no queue: a concurrent second check is busy.
    let held = Arc::clone(&capacity.checks_admitted)
        .try_acquire_owned()
        .expect("slot");
    assert!(matches!(
        capacity.check(request.clone()).await,
        Err(CheckError::Busy)
    ));
    drop(held);
    assert!(capacity.check(request).await.is_ok());
}

#[test]
fn runs_are_sized_to_the_sandboxes_memory() {
    const GIB: u64 = 1 << 30;
    assert_eq!(max_runs(None), MAX_RUNS);
    // A c7i.xlarge (dev): 8 GiB less 1 GiB for the host and 1.5 GiB for the service.
    assert_eq!(max_runs(Some(11 * GIB / 2)), 11);
    assert_eq!(max_runs(Some(64 * GIB)), MAX_RUNS);
    assert_eq!(max_runs(Some(100 << 20)), 1);
}
