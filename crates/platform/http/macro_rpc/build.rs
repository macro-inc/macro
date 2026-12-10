//! Compiles the test-only `.proto` fixture under `tests/fixtures/proto` so
//! `tests/codegen.rs` exercises `macro_rpc_build` code generation end to end.

use std::path::Path;

fn main() {
    macro_rpc_build::build_from(Path::new("tests/fixtures/proto"));
}
