use std::ffi::OsString;

use crate::core::key::{self, Key};

fn os(arguments: &[&str]) -> Vec<OsString> {
    arguments.iter().map(OsString::from).collect()
}
#[test]
fn derives_a_bounded_key_from_the_command() {
    assert_eq!(
        Key::derive(&os(&["cargo", "+nightly", "test", "-p", "soup"])).as_str(),
        "cargo-test"
    );
    assert_eq!(
        Key::derive(&os(&["bun", "run", "build"])).as_str(),
        "bun-run"
    );
    assert_eq!(
        Key::derive(&os(&[
            "/nix/store/abc-cargo/bin/Cargo",
            "--locked",
            "build"
        ]))
        .as_str(),
        "cargo-build"
    );
    assert_eq!(
        Key::derive(&os(&["./scripts/build.sh", "/tmp/out", "A=1"])).as_str(),
        "build.sh"
    );
    assert_eq!(
        Key::derive(&os(&["echo", "a sentence with spaces", "UPPER", "--flag"])).as_str(),
        "echo"
    );
}

#[test]
fn package_label_is_one_shape_valid_package_or_a_fixed_word() {
    assert_eq!(
        key::package(&os(&["cargo", "test", "-p", "soup"])),
        Some("soup".to_string())
    );
    assert_eq!(
        key::package(&os(&["cargo", "test", "-psoup"])),
        Some("soup".to_string())
    );
    assert_eq!(
        key::package(&os(&["cargo", "test", "--package=agent_session"])),
        Some("agent_session".to_string())
    );
    assert_eq!(
        key::package(&os(&["cargo", "test", "-p", "a", "--package", "b"])),
        Some("multiple".to_string())
    );
    assert_eq!(
        key::package(&os(&["cargo", "test", "-p", "a b/c"])),
        Some("other".to_string())
    );
    assert_eq!(key::package(&os(&["cargo", "test", "--", "-p", "x"])), None);
    assert_eq!(
        key::package(&os(&["cargo", "check", "--profile", "dev"])),
        None
    );
}
