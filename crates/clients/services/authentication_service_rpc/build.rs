//! Compile `proto/` into tonic + prost code, `macro_rpc` wrappers, and a
//! descriptor set for reflection.

fn main() {
    macro_rpc_build::build();
}
