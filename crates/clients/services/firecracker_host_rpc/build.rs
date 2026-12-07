//! Generates this service's tonic + prost code and descriptor set from
//! `proto/`.

fn main() {
    macro_rpc_build::build();
}
