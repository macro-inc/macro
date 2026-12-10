#![deny(missing_docs)]

//! The build-script half of `macro_rpc`. A service crate's `build.rs` is
//!
//! ```no_run
//! macro_rpc_build::build();
//! ```
//!
//! [`build`] compiles every `.proto` under `proto/` with the pure-Rust
//! `protox` compiler (no `protoc`), generates tonic + prost code (client and
//! server, no transport), generates `<package>.macro_rpc.rs` typed wrappers
//! (`methods`, `Rpc`, `<Service>Rpc`, `<Service>RpcClient`,
//! `Authorized<Service>`), and writes the encoded file descriptor set the
//! reflection service serves, exported to the crate as
//! `MACRO_RPC_DESCRIPTOR_SET`.
//!
//! Service crates pull all generated items into a private module in one line:
//!
//! ```text
//! mod generated {
//!     macro_rpc::include_proto!("my_service.v1");
//! }
//! ```

use std::path::{Path, PathBuf};

use prost::Message;

mod codegen;

#[cfg(test)]
mod test;

/// Where a service crate keeps its protos: `proto/<package>/v<N>/*.proto`.
pub const PROTO_ROOT: &str = "proto";

/// The environment variable that names the descriptor set's path.
pub const DESCRIPTOR_SET_ENV: &str = "MACRO_RPC_DESCRIPTOR_SET";

/// Compile `proto/`, generate the tonic + prost code, `macro_rpc` typed
/// wrappers (`<package>.macro_rpc.rs`), and the descriptor set, and export the
/// set's path as [`DESCRIPTOR_SET_ENV`]. Call it from `build.rs` only.
///
/// # Panics
///
/// When `proto/` holds no `.proto` file, a proto does not compile (with
/// protox's own message, file and line), or `OUT_DIR` cannot be written: a
/// build script reports failure by panicking.
pub fn build() {
    build_from(Path::new(PROTO_ROOT));
}

/// Like [`build`], reading `.proto` files from `proto_root` instead of
/// [`PROTO_ROOT`].
///
/// # Panics
///
/// When `proto_root` holds no `.proto` file, a proto does not compile, or
/// `OUT_DIR` cannot be written.
#[expect(
    clippy::disallowed_methods,
    reason = "cargo hands build scripts OUT_DIR in their environment"
)]
pub fn build_from(proto_root: &Path) {
    println!("cargo:rerun-if-changed={}", proto_root.display());
    let files = proto_files(proto_root)
        .unwrap_or_else(|error| panic!("{} cannot be read: {error}", proto_root.display()));
    assert!(
        !files.is_empty(),
        "{} holds no .proto file",
        proto_root.display()
    );

    let descriptors =
        protox::compile(&files, [proto_root]).unwrap_or_else(|error| panic!("{error}"));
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

    for (filename, contents) in codegen::generate_packages(&descriptors) {
        let path = out_dir.join(&filename);
        std::fs::write(&path, contents)
            .unwrap_or_else(|error| panic!("{} cannot be written: {error}", path.display()));
    }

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
