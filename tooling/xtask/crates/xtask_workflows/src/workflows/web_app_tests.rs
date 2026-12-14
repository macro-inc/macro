//! `Web App Tests` — the web test suites (Vitest in shards, the functional
//! suite and the browser suites), called by `main_tests` after a push to
//! `main`, nightly and by hand. Generated into `web-app-tests.yml`.
//!
//! They are not PR checks: agents and people run the affected tests while
//! they work, and `main_tests` tells the alerts channel when `main` turns red.
//! The jobs and path filters are `web_app_check_main`'s, shared with its
//! static checks; here they run over the changes since [`BASE_INPUT`].

use gh_workflow::expr::typed::{Bool, Expr, Flag, StepOutput, Str, input};
use gh_workflow::{Event, Job, Workflow, WorkflowCall, WorkflowInput, ZizmorRule};

use crate::workflows::actions::ActionsCheckout;
use crate::workflows::{runners, vars, web_app_check_main};

#[cfg(test)]
mod test;

/// The input naming the commit `main` last passed at; empty runs every suite.
pub(crate) const BASE_INPUT: &str = "base";

/// Run only the Vitest unit/component shards (used by `train_web`).
pub(crate) const UNITS_ONLY: &str = "units_only";

/// Run only the browser/functional/presentation E2E suites (used by `train_e2e`).
pub(crate) const E2E_ONLY: &str = "e2e_only";

/// `Web App Tests`: the web test suites, for `main_tests` and the `web`/`e2e`
/// train lanes, over the changes since [`BASE_INPUT`], or all of them when it
/// is empty.
pub fn web_app_tests() -> Workflow {
    Workflow::new("Web App Tests")
        .on(Event::default().workflow_call(
            WorkflowCall::default()
                .add_input(
                    BASE_INPUT,
                    WorkflowInput::string()
                        .description("The commit main last passed at; empty runs every suite")
                        .required(false)
                        .default(""),
                )
                .add_input(
                    UNITS_ONLY,
                    WorkflowInput::boolean()
                        .description("Run only the Vitest unit shards")
                        .required(false)
                        .default(false),
                )
                .add_input(
                    E2E_ONLY,
                    WorkflowInput::boolean()
                        .description("Run only functional, browser, and presentation E2E suites")
                        .required(false)
                        .default(false),
                )
                .add_input(vars::MAIN_CACHES_INPUT, vars::main_caches_input()),
        ))
        .add_job(web_app_check_main::PATH_CHECK, tests_path_check())
        .add_job(web_app_check_main::TEST, web_app_check_main::test())
        .add_job(
            web_app_check_main::FUNCTIONAL,
            web_app_check_main::functional(),
        )
        .add_job(web_app_check_main::BROWSER, web_app_check_main::browser())
        .add_job(
            web_app_check_main::PPTX_BROWSER,
            web_app_check_main::pptx_browser(),
        )
}

/// Whether to run everything: there is no commit to compare with.
fn every_suite() -> Expr<Bool> {
    input::<Str>(BASE_INPUT).eq("")
}

/// `web_app_check_main`'s path check for the test suites: the same filters, against the commit
/// `main` last passed at, and all of them set when there is none.
fn tests_path_check() -> Job {
    let flag = |output: StepOutput<Flag>| {
        every_suite()
            .or(web_app_check_main::FILTER
                .outputs
                .suite_changed
                .read()
                .is_set())
            .or(output.read().is_set())
            .then_else("true", "false")
    };
    Job::default()
        .timeout_minutes(10u32)
        .runs_on(runners::Runner::TinyNoCache.to_string())
        .add_output(
            web_app_check_main::PATH_CHECK.outputs.should_run.name(),
            flag(web_app_check_main::FILTER.outputs.should_run),
        )
        .add_output(
            web_app_check_main::PATH_CHECK.outputs.i18n_changed.name(),
            flag(web_app_check_main::FILTER.outputs.i18n_changed),
        )
        .add_output(
            web_app_check_main::PATH_CHECK
                .outputs
                .database_grid_changed
                .name(),
            flag(web_app_check_main::FILTER.outputs.database_grid_changed),
        )
        .add_output(
            web_app_check_main::PATH_CHECK
                .outputs
                .comments_changed
                .name(),
            flag(web_app_check_main::FILTER.outputs.comments_changed),
        )
        .add_output(
            web_app_check_main::PATH_CHECK
                .outputs
                .local_runtime_changed
                .name(),
            flag(web_app_check_main::FILTER.outputs.local_runtime_changed),
        )
        .add_output(
            web_app_check_main::PATH_CHECK.outputs.pptx_changed.name(),
            flag(web_app_check_main::FILTER.outputs.pptx_changed),
        )
        // The filter diffs two commits' trees, which needs their history and
        // no blob.
        .add_step(
            ActionsCheckout::new("Checkout Repo")
                .filter("blob:none")
                .fetch_depth(0)
                .sparse_checkout(".github")
                .step()
                .zizmor_ignore(
                    ZizmorRule::Artipacked,
                    "path-check runs git over main's commits",
                ),
        )
        .add_step(
            web_app_check_main::paths_filter_against(Some(input::<Str>(BASE_INPUT)))
                .if_condition(!every_suite()),
        )
}
