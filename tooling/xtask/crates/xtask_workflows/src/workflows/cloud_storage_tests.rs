//! `Cloud Storage Tests` — the workspace's nextest suite against Postgres and
//! Redis, called by `main_tests` after a push to `main`, nightly and by hand.
//! Generated into `cloud_storage_tests.yml`.
//!
//! It is not a PR check: agents and people run the affected tests while they
//! work, and `main_tests` tells the alerts channel when `main` turns red. The
//! path check and test job are `code_check_cloud_storage`'s, shared with its
//! clippy job; here they select the packages the changes since [`BASE_INPUT`]
//! affect, or every package when it is empty.

use gh_workflow::expr::typed::{Str, input};
use gh_workflow::{Event, Workflow, WorkflowCall, WorkflowInput};

use crate::workflows::steps::FluentBuilder;
use crate::workflows::{code_check_cloud_storage, vars};

#[cfg(test)]
mod test;

/// The input naming the commit `main` last passed at; empty runs every test.
pub(crate) const BASE_INPUT: &str = "base";

/// `Cloud Storage Tests`: the nextest suite, for `main_tests`, on the packages
/// the changes since [`BASE_INPUT`] affect, or on all of them when it is empty.
pub fn cloud_storage_tests() -> Workflow {
    Workflow::new("Cloud Storage Tests")
        .on(Event::default().workflow_call(
            WorkflowCall::default()
                .add_input(
                    BASE_INPUT,
                    WorkflowInput::string()
                        .description("The commit main last passed at; empty runs every test")
                        .required(false)
                        .default(""),
                )
                .add_input(vars::MAIN_CACHES_INPUT, vars::main_caches_input()),
        ))
        .map(vars::with_global_env)
        .add_job(
            code_check_cloud_storage::PATH_CHECK,
            code_check_cloud_storage::path_check_against(Some(input::<Str>(BASE_INPUT))),
        )
        .add_job(
            code_check_cloud_storage::TEST,
            code_check_cloud_storage::test(),
        )
}
