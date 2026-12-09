//! `proto code check` — validates Macro's `.proto` files with `buf` (schema
//! build, formatting, and lint) from the `proto-lint` Nix dev shell. Generated
//! into `code_check_proto.yml`. `PR CI` calls it only when [`PATHS`] changed,
//! and `CI gate` reads the call's result.

use gh_workflow::{Event, Job, Level, Permissions, Step, Workflow, WorkflowCall};
use xtask_paths::RepoGlob;

use crate::workflows::{runners, steps};

/// Files whose change makes `PR CI` call this workflow.
///
/// Vendored WhatsApp/Signal protos are excluded inside `checks/proto_check.py`
/// rather than via `!` patterns here (`dorny/paths-filter` defaults to
/// `predicate-quantifier: some`, where a standalone `!` matches every other
/// file in the repository).
pub const PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("**/*.proto"),
    xtask_paths::repo_glob!("buf.yaml"),
    xtask_paths::repo_glob!("nix/proto-lint.nix"),
    xtask_paths::repo_glob!("checks/proto_check.py"),
    xtask_paths::repo_glob!("checks/tests/test_proto_check.py"),
    xtask_paths::repo_glob!(".github/actions/setup-nix/**"),
    xtask_paths::repo_glob!(".github/actions/setup-nix-dev-shell/**"),
    xtask_paths::repo_glob!(".github/actions/teardown-nix/**"),
    xtask_paths::repo_glob!(".github/workflows/code_check_proto.yml"),
];

/// Build the workflow.
pub fn code_check_proto() -> Workflow {
    Workflow::new("proto code check")
        // Read-only: the workflow only checks out code and runs proto validation.
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default().workflow_call(WorkflowCall::default()))
        .add_job("proto", proto_check())
}

fn proto_check() -> Job {
    Job::default()
        .timeout_minutes(15u32)
        .name("Proto format, lint & schema")
        .runs_on(runners::Runner::Small.to_string())
        .add_step(steps::checkout(false, false))
        .add_step(steps::mount_nix_cache_volume())
        .add_step(steps::setup_nix())
        .add_step(steps::setup_dev_shell_named("proto-lint"))
        .add_step(Step::new("Validate .proto files").run("python3 checks/proto_check.py"))
        .add_step(
            Step::new("Run proto check unit tests")
                .run("python3 -m unittest -v checks/tests/test_proto_check.py")
                .add_env(("REQUIRE_BUF", "1")),
        )
        .add_step(steps::teardown_nix())
}
