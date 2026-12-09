use super::*;

use std::path::PathBuf;

#[test]
fn reads_existing_recording_fixture_from_disk() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../core/fixtures/real/subagent_macro_inmem.jsonl");

    let text = FsRecordingReader
        .read_to_string(&fixture)
        .expect("read existing real fixture");
    assert!(text.contains("\"direction\": \"to_server\""));
}

#[test]
fn returns_not_found_for_missing_file() {
    let missing = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("this-recording-does-not-exist-fold-jsonl.jsonl");

    let error = FsRecordingReader
        .read_to_string(&missing)
        .expect_err("missing file must return io::Error");
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
}
