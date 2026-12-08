//! Required PR checks for the call transcription agent
//! (`services/transcription_service`): its Python unit tests.

use gh_workflow::{
    Defaults, Event, Job, Level, Permissions, RunDefaults, Step, Workflow, WorkflowCall,
};
use xtask_paths::RepoGlob;

use crate::workflows::actions::ActionsSetupPython;
use crate::workflows::{runners, steps};

/// Changes that must run the transcriber tests.
pub const PATHS: &[RepoGlob<'static>] = &[
    xtask_paths::repo_glob!("services/transcription_service/**"),
    xtask_paths::repo_glob!(".github/workflows/code_check_transcription.yml"),
];

/// The Python the agent's Dockerfile builds on.
const PYTHON_VERSION: &str = "3.13";

/// Build the required PR workflow for transcription agent changes.
pub fn code_check_transcription() -> Workflow {
    Workflow::new("transcription agent code check")
        .on(Event::default().workflow_call(WorkflowCall::default()))
        .permissions(Permissions::default().contents(Level::Read))
        .add_job(
            "test",
            Job::default()
                .name("Test")
                .runs_on(runners::Runner::Small.to_string())
                .timeout_minutes(15u32)
                .defaults(
                    Defaults::default().run(RunDefaults::default().working_directory(
                        xtask_paths::repo_dir!("services/transcription_service").to_string(),
                    )),
                )
                .add_step(steps::checkout(false, false))
                .add_step(
                    ActionsSetupPython::new("Setup Python")
                        .python_version(PYTHON_VERSION)
                        .step(),
                )
                // resemblyzer pulls in torch; the CPU build is a fraction of
                // the CUDA one PyPI serves, and the tests need no GPU.
                .add_step(Step::new("Install dependencies").run(indoc::indoc! {"
                    set -euo pipefail
                    python -m pip install --index-url https://download.pytorch.org/whl/cpu torch
                    python -m pip install -r requirements.txt
                "}))
                .add_step(Step::new("Run transcriber tests").run("python -m unittest -v")),
        )
}
