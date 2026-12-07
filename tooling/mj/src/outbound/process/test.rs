use std::ffi::OsString;

use crate::core::measurement::{Ending, Executor, Job};
use crate::outbound::process::LocalExecutor;

fn os(arguments: &[&str]) -> Vec<OsString> {
    arguments.iter().map(OsString::from).collect()
}
fn run_shell(script: &str) -> Ending {
    let command = os(&["sh", "-c", script]);
    let job = Job {
        command: &command,
        environment: vec![],
        removed_environment: &[],
    };
    LocalExecutor.run(&job).ending
}

#[test]
fn passes_exit_codes_and_signals_through() {
    assert_eq!(run_shell("exit 0").exit_code(), 0);
    assert_eq!(run_shell("exit 7").exit_code(), 7);
    assert_eq!(run_shell("kill -TERM $$"), Ending::Signalled(libc::SIGTERM));
    assert_eq!(run_shell("kill -TERM $$").exit_code(), 143);
    assert_eq!(run_shell("kill -KILL $$").exit_code(), 137);

    let missing = os(&["mj-test-no-such-program"]);
    let job = Job {
        command: &missing,
        environment: vec![],
        removed_environment: &[],
    };
    assert_eq!(LocalExecutor.run(&job).ending, Ending::NotStarted(127));
}
