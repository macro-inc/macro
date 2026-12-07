//! Built only by the email end-to-end suite's build, never run: building it
//! makes cargo build this package's real binaries under the same features as
//! `cargo test`, so that build shares the test job's compiled units.

#[test]
fn service_binary_builds() {
    assert!(std::path::Path::new(env!("CARGO_BIN_EXE_document_storage_service")).exists());
}
