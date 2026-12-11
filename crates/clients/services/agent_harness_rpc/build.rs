//! Compiles `proto/agent_harness/v1/internal.proto` into `OUT_DIR`.

fn main() {
    macro_rpc_build::build();
}
