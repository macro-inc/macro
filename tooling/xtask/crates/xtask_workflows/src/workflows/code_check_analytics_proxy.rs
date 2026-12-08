//! Required PR checks for the analytics proxy Worker.

use gh_workflow::{
    Defaults, Event, Job, Level, Permissions, RunDefaults, Step, Workflow, WorkflowCall,
};
use xtask_paths::RepoGlob;

use crate::workflows::actions::ActionsSetupNode;
use crate::workflows::{runners, steps};

/// Changes that must run the Worker typecheck and tests.
pub const PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("services/analytics_proxy_service/**"),
    xtask_paths::repo_glob!(".github/workflows/code_check_analytics_proxy.yml"),
];

/// Build the required PR workflow for analytics-proxy changes.
pub fn code_check_analytics_proxy() -> Workflow {
    Workflow::new("analytics proxy code check")
        .on(Event::default().workflow_call(WorkflowCall::default()))
        .permissions(Permissions::default().contents(Level::Read))
        .add_job(
            "test",
            Job::default()
                .name("Test")
                .runs_on(runners::Runner::Small.to_string())
                .timeout_minutes(10u32)
                .defaults(
                    Defaults::default().run(RunDefaults::default().working_directory(
                        xtask_paths::repo_dir!("services/analytics_proxy_service").to_string(),
                    )),
                )
                .add_step(steps::checkout(false, false))
                .add_step(
                    ActionsSetupNode::new("Setup Node")
                        .node_version("22")
                        .step(),
                )
                .add_step(steps::setup_bun())
                .add_step(Step::new("Install dependencies").run("bun install --frozen-lockfile"))
                .add_step(Step::new("Typecheck").run("bun run gen-types && bun run check"))
                .add_step(Step::new("Run Worker tests").run("bun test")),
        )
}
