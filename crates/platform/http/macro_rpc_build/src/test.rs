use pretty_assertions::assert_eq;

use super::proto_files;

#[test]
fn every_proto_under_the_root_is_found_in_order_and_nothing_else() {
    let root = tempfile::tempdir().unwrap();
    for file in [
        "shelf/v2/shelf.proto",
        "shelf/v1/shelf.proto",
        "shelf/v1/README.md",
        "a/v1/a.proto",
    ] {
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    let found: Vec<_> = proto_files(root.path())
        .unwrap()
        .into_iter()
        .map(|path| path.strip_prefix(root.path()).unwrap().to_owned())
        .collect();

    assert_eq!(
        found,
        [
            "a/v1/a.proto",
            "shelf/v1/shelf.proto",
            "shelf/v2/shelf.proto"
        ]
        .map(std::path::PathBuf::from)
        .to_vec()
    );
}

#[test]
fn a_missing_root_is_an_error() {
    assert!(proto_files(std::path::Path::new("no/such/proto")).is_err());
}
