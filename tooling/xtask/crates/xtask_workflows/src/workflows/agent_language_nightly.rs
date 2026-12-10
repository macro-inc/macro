//! `Agent language nightly` — the long checks of the SDK program language
//! (`crates/ai/code_mode/agent_language`): the upstream TypeScript and Test262 corpora
//! through the differential harness, many generated programs, SDK-calling
//! programs through both analyzer oracles, long property tests, each fuzz
//! target for ten minutes, and cargo-mutants. Generated into
//! `agent_language_nightly.yml`.
//!
//! Not part of `PR CI` (`agent_language_check.yml` is): it runs nightly on
//! `main` and on a branch by hand (`workflow_dispatch`), and posts nothing; a
//! failure is a red run.

use gh_workflow::{Event, Job, Level, Permissions, Schedule, Step, Workflow, WorkflowDispatch};

use crate::workflows::agent_language_check::{finish, language_job};

/// 07:00 UTC, after the other nightly suites.
const NIGHTLY: &str = "0 7 * * *";

const FUZZ_TARGETS: [&str; 4] = [
    "parse_bytes",
    "parse_structured",
    "analyze_structured",
    "roundtrip",
];

/// Build the workflow.
pub fn agent_language_nightly() -> Workflow {
    Workflow::new("Agent language nightly")
        .permissions(Permissions {
            contents: Some(Level::Read),
            ..Default::default()
        })
        .on(Event::default()
            .add_schedule(Schedule::new(NIGHTLY))
            .workflow_dispatch(WorkflowDispatch::default()))
        .add_job("corpora", corpora())
        .add_job("fuzz", fuzz())
        .add_job("mutants", mutants())
}

/// Upstream corpora (fetched), generated programs, oracles, long proptests.
fn corpora() -> Job {
    finish(
        language_job("Corpora, generated programs and oracles", 90)
            .add_step(Step::new("Upstream corpora").run("just agent-language-differential-full"))
            .add_step(Step::new("Generated programs").run("just agent-language-generated 20000"))
            .add_step(
                Step::new("SDK programs through the oracles")
                    .run("just agent-language-oracles-generated 2000"),
            )
            .add_step(
                Step::new("Property tests")
                    .run("cargo test -p agent_language --test generated")
                    .add_env(("PROPTEST_CASES", "20000")),
            ),
    )
}

/// Each fuzz target for ten minutes.
fn fuzz() -> Job {
    finish(
        FUZZ_TARGETS
            .iter()
            .fold(language_job("Fuzz", 60), |job, target| {
                job.add_step(
                    Step::new(format!("Fuzz {target}"))
                        .run(format!("just agent-language-fuzz-long {target} 600")),
                )
            }),
    )
}

/// Mutation testing of the parser, rules and analyzer.
fn mutants() -> Job {
    finish(
        language_job("Mutants", 240)
            .add_step(Step::new("cargo-mutants").run("just agent-language-mutants")),
    )
}
