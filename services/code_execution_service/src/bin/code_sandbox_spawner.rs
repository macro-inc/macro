//! PID 1 of the code execution service's container, and the only process
//! in it with a capability; see `code_execution_sandbox::spawner`.

fn main() -> std::process::ExitCode {
    code_execution_sandbox::spawner::main()
}
