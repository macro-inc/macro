use clap::Parser;
use semver::Version;

use super::*;

/// `runtime` alone, as the root parses it.
#[derive(Debug, clap::Parser)]
struct Root {
    #[command(subcommand)]
    runtime: RuntimeCommandLine,
}

fn parse(line: &[&str]) -> RuntimeCommandLine {
    Root::try_parse_from(std::iter::once("runtime").chain(line.iter().copied()))
        .unwrap()
        .runtime
}

#[test]
fn set_desired_takes_a_version_or_newest_and_what_was_read() {
    let RuntimeCommandLine::SetDesired {
        choice,
        expected,
        yes,
    } = parse(&["set-desired", "3.0.148", "--expected", "3.0.147"])
    else {
        panic!("not set-desired");
    };
    assert_eq!(
        set_desired(choice, expected.and_then(|Expected(version)| version)),
        RuntimeCommand::SetDesired {
            choice: RuntimeChoice::Version {
                version: Version::new(3, 0, 148),
            },
            expected: Some(Version::new(3, 0, 147)),
        }
    );
    assert!(!yes);

    let RuntimeCommandLine::SetDesired {
        choice, expected, ..
    } = parse(&["set-desired", "newest", "--expected", "unset", "--yes"])
    else {
        panic!("not set-desired");
    };
    assert_eq!(choice, Choice(RuntimeChoice::Newest));
    assert_eq!(expected, Some(Expected(None)));
}

#[test]
fn set_desired_refuses_what_is_neither_a_version_nor_newest() {
    for line in [
        &["set-desired", "latest"][..],
        &["set-desired", "3.0"][..],
        &["set-desired", "3.0.148", "--expected", "none"][..],
    ] {
        assert!(
            Root::try_parse_from(std::iter::once("runtime").chain(line.iter().copied())).is_err(),
            "{line:?}"
        );
    }
}

#[test]
fn update_and_status_parse() {
    let computer = "01930000-0000-7000-8000-0000000000c1";
    let RuntimeCommandLine::Update {
        computer: parsed,
        wait,
        yes,
        ..
    } = parse(&[
        "update",
        "--computer",
        computer,
        "--request",
        "./request.json",
        "--wait",
        "--yes",
    ])
    else {
        panic!("not update");
    };
    assert_eq!(parsed.to_string(), computer);
    assert!(wait && yes);
    assert!(matches!(
        parse(&["status", computer]),
        RuntimeCommandLine::Status { .. }
    ));
}

#[test]
fn abandon_takes_an_update_and_a_closed_reason() {
    let id = "01930000-0000-7000-8000-0000000000a1";
    let RuntimeCommandLine::Abandon {
        id: parsed,
        reason,
        yes,
    } = parse(&["abandon", id, "--reason", "recreate", "--yes"])
    else {
        panic!("not abandon");
    };
    assert_eq!(parsed.to_string(), id);
    assert_eq!(AbandonReason::from(reason), AbandonReason::Recreate);
    assert!(yes);
    for line in [
        &["abandon", id][..],
        &["abandon", id, "--reason", "because"][..],
        &["abandon", "not-an-id", "--reason", "other"][..],
    ] {
        assert!(
            Root::try_parse_from(std::iter::once("runtime").chain(line.iter().copied())).is_err(),
            "{line:?}"
        );
    }
}
