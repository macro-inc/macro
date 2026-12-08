#![deny(missing_docs)]

//! The build-script half of `macro_rpc`. A service crate's `build.rs` is
//!
//! ```no_run
//! macro_rpc_build::build();
//! ```
//!
//! [`build`] compiles every `.proto` under `proto/` with the pure-Rust
//! `protox` compiler (no `protoc`), generates tonic + prost code (client and
//! server, no transport) into `OUT_DIR`, and writes the encoded file
//! descriptor set the reflection service serves, exported to the crate as
//! `MACRO_RPC_DESCRIPTOR_SET`:
//!
//! ```text
//! pub const FILE_DESCRIPTOR_SET: &[u8] = include_bytes!(env!("MACRO_RPC_DESCRIPTOR_SET"));
//! ```

use std::path::{Path, PathBuf};

use prost::Message;

#[cfg(test)]
mod test;

/// Where a service crate keeps its protos: `proto/<package>/v<N>/*.proto`.
pub const PROTO_ROOT: &str = "proto";

/// The environment variable that names the descriptor set's path.
pub const DESCRIPTOR_SET_ENV: &str = "MACRO_RPC_DESCRIPTOR_SET";

/// Compile `proto/`, generate the tonic + prost code and the descriptor set,
/// and export the set's path as [`DESCRIPTOR_SET_ENV`]. Call it from
/// `build.rs` only.
///
/// # Panics
///
/// When `proto/` holds no `.proto` file, a proto does not compile (with
/// protox's own message, file and line), or `OUT_DIR` cannot be written: a
/// build script reports failure by panicking.
#[expect(
    clippy::disallowed_methods,
    reason = "cargo hands build scripts OUT_DIR in their environment"
)]
pub fn build() {
    println!("cargo:rerun-if-changed={PROTO_ROOT}");
    let files = proto_files(Path::new(PROTO_ROOT))
        .unwrap_or_else(|error| panic!("{PROTO_ROOT}/ cannot be read: {error}"));
    assert!(!files.is_empty(), "{PROTO_ROOT}/ holds no .proto file");

    let descriptors =
        protox::compile(&files, [PROTO_ROOT]).unwrap_or_else(|error| panic!("{error}"));
    let out_dir = PathBuf::from(
        std::env::var("OUT_DIR").unwrap_or_else(|error| panic!("cargo sets OUT_DIR: {error}")),
    );
    let descriptor_set = out_dir.join("file_descriptor_set.bin");
    std::fs::write(&descriptor_set, descriptors.encode_to_vec())
        .unwrap_or_else(|error| panic!("the descriptor set cannot be written: {error}"));
    println!(
        "cargo:rustc-env={DESCRIPTOR_SET_ENV}={}",
        descriptor_set.display()
    );

    tonic_prost_build::configure()
        .build_client(true)
        .build_server(true)
        .build_transport(false)
        .compile_fds(descriptors)
        .unwrap_or_else(|error| panic!("tonic cannot write its code: {error}"));
}

/// Every `.proto` under `directory`, sorted so the output is stable.
fn proto_files(directory: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    collect(directory, &mut files)?;
    files.sort();
    Ok(files)
}

fn collect(directory: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            collect(&path, files)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension == "proto")
        {
            files.push(path);
        }
    }
    Ok(())
}
