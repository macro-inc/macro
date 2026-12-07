//! Compiles `proto/` with the pure-Rust `protox` compiler (no `protoc`
//! binary), generates tonic + prost code from it, and writes the encoded
//! file descriptor set the reflection service serves.

use prost::Message;

const PROTO_ROOT: &str = "proto";
const INTERNAL_PROTO: &str = "proto/authentication_service/v1/internal.proto";

#[expect(
    clippy::disallowed_methods,
    reason = "cargo hands build scripts OUT_DIR in their environment"
)]
fn main() {
    println!("cargo:rerun-if-changed={PROTO_ROOT}");

    let descriptors =
        protox::compile([INTERNAL_PROTO], [PROTO_ROOT]).expect("the internal proto compiles");
    let out_dir = std::path::PathBuf::from(
        std::env::var("OUT_DIR").expect("cargo sets OUT_DIR for build scripts"),
    );
    std::fs::write(
        out_dir.join("internal_descriptor.bin"),
        descriptors.encode_to_vec(),
    )
    .expect("the descriptor set can be written into OUT_DIR");

    tonic_prost_build::configure()
        .build_client(true)
        .build_server(true)
        .build_transport(false)
        .compile_fds(descriptors)
        .expect("tonic can write generated code into OUT_DIR");
}
