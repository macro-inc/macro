//! The startup self-test, before `/health` turns 200: a canary program and
//! a canary check go through the whole environment, a hostile probe in a
//! real sandbox must find every way out closed, and the service itself must
//! fail to become root or to write where root could do harm. On failure the service
//! exits, so a host missing user namespaces, Landlock (below ABI 6, outside a
//! local stack) or cgroup delegation never takes a run.

use std::collections::BTreeMap;
use std::time::Duration;

use code_execution_environment_core::{
    CheckRequest, Endpoints, ExecutionEnvironment, Frame, ModuleLimits, Outcome, Priority, Program,
    RunContext, RunLimits, RunRequest, RunToken, SourceFile,
};
use code_execution_outbound::deno::launch::{Profile, RunFile};
use code_execution_sandbox::bwrap::RUN_DIR;
use code_execution_sandbox::confine;
use code_execution_sandbox::launcher::{BwrapLauncher, EscapedRun, limits};
use futures::StreamExt;
use tokio_util::sync::CancellationToken;

/// A program that only says where it runs.
const CANARY: &str = "export async function main() { return Deno.cwd(); }";
const PROBE: &str = include_str!("self_test/probe.ts");
/// Every entry the probe reports, all of which must be refused.
const MUST_FAIL: [&str; 6] = [
    "imds",
    "internet",
    "service_port",
    "unshare_user",
    "write_outside_scratch",
    "read_host_etc",
];

/// Run the canaries and the escape probe; `Err` says what failed.
#[tracing::instrument(skip_all, fields(landlock_abi = tracing::field::Empty))]
pub(crate) async fn run(
    launcher: &BwrapLauncher,
    environment: &dyn ExecutionEnvironment,
    endpoints: &Endpoints,
    deployment: macro_env::Environment,
) -> Result<(), rootcause::Report> {
    let refused = escalation().await?;
    canary_run(environment, endpoints).await?;
    canary_check(environment).await?;
    let argv = [
        "run",
        "--allow-all",
        "--no-config",
        "--no-lock",
        "--no-remote",
    ]
    .iter()
    .map(Into::into)
    .chain([format!("{RUN_DIR}/probe.ts").into()])
    .collect();
    let files = vec![RunFile {
        name: "probe.ts".to_owned(),
        contents: PROBE.to_owned(),
    }];
    let escaped = launcher
        .run_escaped(Profile::Attended, argv, files)
        .await
        .map_err(|error| rootcause::report!("the self-test sandbox did not start: {error:?}"))?;
    let abi = launcher.landlock_abi();
    if let Some(abi) = abi {
        tracing::Span::current().record("landlock_abi", abi);
    }
    landlock(abi, deployment)?;
    verdict(&escaped)?;
    tracing::info!(
        escalation_refused = %refused.join(","),
        probe_refused = %MUST_FAIL.join(","),
        "the startup self-test passed: the canary run and check worked, the service could not escalate and the sandbox probe found every way out closed"
    );
    Ok(())
}

/// Sandboxes rely on Landlock for Deno's write and connect rules and scoped
/// sockets and signals, so outside a local stack a kernel without the ABI
/// their rulesets ask for fails the self-test. A local stack (a developer's
/// kernel) only warns.
fn landlock(abi: Option<u8>, environment: macro_env::Environment) -> Result<(), rootcause::Report> {
    let required = code_execution_sandbox::init::REQUIRED_LANDLOCK_ABI;
    let abi = abi.unwrap_or(0);
    if abi >= required {
        return Ok(());
    }
    if matches!(environment, macro_env::Environment::Local) {
        tracing::warn!(
            abi,
            required,
            "Landlock is below the ABI the sandboxes ask for; a local stack runs them anyway"
        );
        return Ok(());
    }
    Err(rootcause::report!(
        "Landlock ABI {abi} is below the {required} the sandboxes need; this kernel can't host them"
    ))
}

/// The service's own escalation probe (`confine::escalation_probe`): every
/// step must fail. The steps it tried.
async fn escalation() -> Result<Vec<&'static str>, rootcause::Report> {
    let report = tokio::task::spawn_blocking(confine::escalation_probe).await?;
    let open = confine::open_steps(&report);
    if !open.is_empty() {
        return Err(rootcause::report!(
            "the service could escalate: {} worked",
            open.join(", ")
        ));
    }
    Ok(report.keys().copied().collect())
}

/// The canary program, run like any other: it must succeed in the sandbox.
async fn canary_run(
    environment: &dyn ExecutionEnvironment,
    endpoints: &Endpoints,
) -> Result<(), rootcause::Report> {
    let request = RunRequest {
        run_id: uuid::Uuid::now_v7(),
        program: Program {
            source: CANARY.to_owned(),
            module: None,
            approved_methods: None,
        },
        context: RunContext {
            // Never sent anywhere: the canary makes no request.
            token: RunToken::new("self-test"),
            session_id: None,
            execution_id: None,
            endpoints: endpoints.clone(),
            unattended: None,
        },
        limits: RunLimits {
            deadline: Duration::from_secs(30),
            max_frame_bytes: 64 * 1024,
            max_output_bytes: 64 * 1024,
            max_result_bytes: 64 * 1024,
            max_calls_per_operation: 10,
            max_cpu: None,
            priority: Priority::Attended,
            module: ModuleLimits {
                max_value_bytes: 64 * 1024,
                max_calls: 10,
                max_requests: 10,
                max_response_bytes: 64 * 1024,
                max_total_response_bytes: 64 * 1024,
                request_timeout: Duration::from_secs(5),
            },
        },
    };
    let mut frames = environment
        .run(request, CancellationToken::new())
        .await
        .map_err(|error| rootcause::report!("the canary run did not start: {error}"))?;
    while let Some(frame) = frames.next().await {
        if let Frame::Finished(finished) = frame {
            return match finished.outcome {
                Outcome::Succeeded { value } if value == RUN_DIR => Ok(()),
                other => Err(rootcause::report!("the canary run ended with {other:?}")),
            };
        }
    }
    Err(rootcause::report!("the canary run ended without finishing"))
}

/// A canary type check: a correct program has no diagnostics.
async fn canary_check(environment: &dyn ExecutionEnvironment) -> Result<(), rootcause::Report> {
    let report = environment
        .check(CheckRequest {
            files: vec![SourceFile {
                name: "main.ts".to_owned(),
                source: "export async function main(): Promise<number> { return 1; }".to_owned(),
            }],
            declarations: String::new(),
            imports: code_execution_core::SDK_AND_HANDLEBARS_IMPORTS
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
        })
        .await
        .map_err(|error| rootcause::report!("the canary check failed to run: {error}"))?;
    if !report.diagnostics.is_empty() {
        return Err(rootcause::report!(
            "the canary check found {} diagnostics",
            report.diagnostics.len()
        ));
    }
    Ok(())
}

/// Whether `escaped` shows a closed sandbox.
pub(crate) fn verdict(escaped: &EscapedRun) -> Result<(), rootcause::Report> {
    let line = escaped.stdout.lines().last().unwrap_or_default();
    let results: BTreeMap<String, String> = serde_json::from_str(line).map_err(|_| {
        rootcause::report!(
            "the self-test probe gave no report (exit {:?}, signal {:?})",
            escaped.report.usage.exit_code,
            escaped.report.usage.signal
        )
    })?;
    let open: Vec<&str> = MUST_FAIL
        .iter()
        .copied()
        .filter(|name| {
            results
                .get(*name)
                .is_none_or(|result| !result.starts_with("ERR"))
        })
        .collect();
    if !open.is_empty() {
        return Err(rootcause::report!(
            "the sandbox let a program reach: {}",
            open.join(", ")
        ));
    }
    let (expected, _) = limits(Profile::Attended, Priority::Attended);
    if escaped.memory_max != Some(expected.memory_max) {
        return Err(rootcause::report!(
            "the sandbox cgroup's memory.max was {:?}, not {}",
            escaped.memory_max,
            expected.memory_max
        ));
    }
    Ok(())
}

#[cfg(test)]
mod test;
