use std::ffi::OsString;

use clap::{CommandFactory, Parser};

use crate::core::key::Key;
use crate::inbound::cli::Cli;

#[test]
fn cli_definition_is_consistent() {
    Cli::command().debug_assert();
}

#[test]
fn help_and_version_are_clap_exits() {
    let help = Cli::try_parse_from(os(&["mj", "--help"])).unwrap_err();
    assert_eq!(help.kind(), clap::error::ErrorKind::DisplayHelp);
    assert_eq!(help.exit_code(), 0);

    let missing = Cli::try_parse_from(os(&["mj", "--name", "x"])).unwrap_err();
    assert_eq!(missing.exit_code(), 2);

    for invalid in [
        &["mj", "--name", "Bad", "--", "true"][..],
        &["mj", "--label", "nokv", "--", "true"][..],
    ] {
        let error = Cli::try_parse_from(os(invalid)).unwrap_err();
        assert_eq!(error.kind(), clap::error::ErrorKind::ValueValidation);
        assert_eq!(error.exit_code(), 2);
    }
}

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
    assert_eq!(cli.labels, vec!["profile=dev".parse().unwrap()]);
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
