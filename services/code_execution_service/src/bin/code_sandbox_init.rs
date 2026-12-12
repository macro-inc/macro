//! The first process inside every code-execution sandbox; see
//! `code_execution_sandbox::init`.

fn main() -> std::process::ExitCode {
    code_execution_sandbox::init::main()
}
