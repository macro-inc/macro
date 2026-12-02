//! `Deploy CLA Worker` — deploys the `cla-worker` Cloudflare Worker
//! (`services/cla_service`) via wrangler. Generated into
//! `deploy_cla_worker.yml`.
//!
//! Push to `main` (path-gated) auto-deploys; `workflow_dispatch` allows a
//! manual redeploy. There is a single production instance — the worker is a
//! legal-record store, not something with meaningful dev/prod split. The
//! `deploy` script applies pending D1 migrations before `wrangler deploy`.

use gh_workflow::expr::typed::github;
use gh_workflow::{
    Concurrency, Event, Job, Level, Permissions, Push, Run, Step, Use, Workflow, WorkflowDispatch,
};

use crate::workflows::actions::ActionsSetupNode;
use crate::workflows::{runners, steps, vars};

/// Build the workflow.
pub fn deploy_cla_worker() -> Workflow {
    Workflow::new("Deploy CLA Worker")
        .on(Event::default()
            .push(
                Push::default()
                    .add_branch("main")
                    .add_path(xtask_paths::repo_glob!(
                        ".github/workflows/deploy_cla_worker.yml"
                    ))
                    .add_path(xtask_paths::repo_glob!("services/cla_service/**")),
            )
            .workflow_dispatch(WorkflowDispatch::default()))
        .concurrency(Concurrency::new(github().workflow().to_string()).cancel_in_progress(false))
        .add_job("deploy", deploy())
}

fn deploy() -> Job {
    Job::default()
        .name("Deploy to Cloudflare")
        .runs_on(runners::Runner::Small.with_priority(runners::JobPriority::Production))
        // Explicit least privilege rather than the repo default, which this
        // job would otherwise inherit while holding the Cloudflare API token.
        // Checking out the source is all it needs from GitHub.
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .add_step(steps::checkout(false, false))
        .add_step(steps::setup_bun())
        .add_step(setup_node())
        .add_step(install_deps())
        .add_step(deploy_step())
}

fn setup_node() -> Step<Use> {
    ActionsSetupNode::new("Setup Node")
        .node_version("22")
        .step()
}

fn install_deps() -> Step<Run> {
    Step::new("Install dependencies")
        .run("bun install --frozen-lockfile")
        .working_directory(xtask_paths::repo_dir!("services/cla_service"))
}

fn deploy_step() -> Step<Run> {
    Step::new("Deploy with wrangler")
        .run("bun run deploy")
        .working_directory(xtask_paths::repo_dir!("services/cla_service"))
        .add_env(("CLOUDFLARE_API_TOKEN", vars::CLOUDFLARE_API_TOKEN))
        .add_env(("CLOUDFLARE_ACCOUNT_ID", vars::CLOUDFLARE_ACCOUNT_ID))
}
