use super::*;

#[test]
fn replaces_the_contents_whole() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("macrod.toml");
    std::fs::write(&path, "old = true\n").unwrap();

    write(&path, b"new = true\n").unwrap();

    assert_eq!(std::fs::read_to_string(&path).unwrap(), "new = true\n");
    let names: Vec<_> = std::fs::read_dir(directory.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["macrod.toml"]);
}

#[test]
fn a_failed_write_leaves_the_destination_and_no_temporary_file() {
    let directory = tempfile::tempdir().unwrap();
    // A non-empty directory where the file should go: the rename fails.
    let destination = directory.path().join("macrod.toml");
    std::fs::create_dir(&destination).unwrap();
    std::fs::write(destination.join("child"), "kept").unwrap();

    assert!(write(&destination, b"new = true\n").is_err());

    assert_eq!(
        std::fs::read_to_string(destination.join("child")).unwrap(),
        "kept"
    );
    let names: Vec<_> = std::fs::read_dir(directory.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names, ["macrod.toml"]);
}

#[cfg(unix)]
#[test]
fn only_the_owner_can_read_it() {
    use std::os::unix::fs::PermissionsExt as _;

    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("macrod.toml");
    std::fs::write(&path, "").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();

    write(&path, b"token = \"secret\"\n").unwrap();

    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[cfg(unix)]
#[test]
fn a_symlinked_file_is_written_through() {
    let directory = tempfile::tempdir().unwrap();
    let target = directory.path().join("real.toml");
    let link = directory.path().join("macrod.toml");
    std::fs::write(&target, "old = true\n").unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();

    write(&link, b"new = true\n").unwrap();

    assert!(
        std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "new = true\n");
}
