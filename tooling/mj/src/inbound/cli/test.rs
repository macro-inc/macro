use std::ffi::OsString;

use clap::Parser;

use crate::core::key::Key;
use crate::inbound::cli::Cli;

fn os(arguments: &[&str]) -> Vec<OsString> {
    arguments.iter().map(OsString::from).collect()
}
#[test]
fn cli_takes_name_labels_and_the_command_after_double_dash() {
    let cli = Cli::try_parse_from(os(&[
        "mj",
        "--name",
        "full-cargo-check",
        "--label",
        "profile=dev",
        "--",
        "cargo",
        "check",
        "--name",
    ]))
    .unwrap();

    assert_eq!(cli.name, Some(Key::parse("full-cargo-check").unwrap()));
    assert_eq!(cli.labels, vec![("profile".to_string(), "dev".to_string())]);
    assert_eq!(cli.command, os(&["cargo", "check", "--name"]));
}

#[test]
fn cli_rejects_unbounded_names_and_labels() {
    assert!(Cli::try_parse_from(os(&["mj", "--name", "Has Spaces", "--", "true"])).is_err());
    assert!(Cli::try_parse_from(os(&["mj", "--name", "-leading", "--", "true"])).is_err());
    assert!(Cli::try_parse_from(os(&["mj", "--label", "novalue", "--", "true"])).is_err());
    assert!(Cli::try_parse_from(os(&["mj", "--label", "Key=v", "--", "true"])).is_err());
    assert!(Cli::try_parse_from(os(&["mj", "--name", "x"])).is_err());
}
