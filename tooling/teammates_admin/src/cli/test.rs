use super::*;

#[test]
fn each_refusal_has_its_own_exit_code() {
    let refusals = [
        (
            AdminError::Invalid {
                message: String::new(),
            },
            3,
        ),
        (
            AdminError::NotFound {
                message: String::new(),
            },
            4,
        ),
        (
            AdminError::Conflict {
                message: String::new(),
            },
            5,
        ),
        (
            AdminError::Refused {
                message: String::new(),
            },
            6,
        ),
        (AdminError::Unauthorized, 7),
        (
            AdminError::Unavailable {
                message: String::new(),
            },
            8,
        ),
        (
            AdminError::Upstream {
                message: String::new(),
            },
            8,
        ),
        (
            AdminError::NotYet {
                area: String::new(),
            },
            9,
        ),
        (
            AdminError::Busy {
                message: String::new(),
            },
            11,
        ),
        (AdminError::Internal, 1),
    ];

    for (error, code) in refusals {
        assert_eq!(Exit::of(&error) as u8, code, "{error:?}");
    }
    assert_eq!(Failure::not_confirmed().exit as u8, 10);
}

#[test]
fn env_names_one_environment_each() {
    assert!(matches!(Environment::from(Env::Dev), Environment::Develop));
    assert!(matches!(
        Environment::from(Env::Prod),
        Environment::Production
    ));
    assert!(matches!(Environment::from(Env::Local), Environment::Local));
}

use clap::{CommandFactory, Parser};

use crate::{Cli, Command, operate};

const COMPUTER: &str = "01930000-0000-7000-8000-0000000000c1";
const AGENT: &str = "macro|agent@example.com";

#[test]
fn root_command_is_consistent() {
    Cli::command().debug_assert();
}

#[tokio::test]
async fn operator_dispatch_requires_an_environment_in_every_area() {
    let commands: &[&[&str]] = &[
        &["status"],
        &["agents", "list", "--owner", "person@example.com"],
        &[
            "brain-migrations",
            "status",
            AGENT,
            "--internal-api-key-file",
            "key",
        ],
        &["hosts", "list"],
        &["computers", "list"],
        &["proxies", "status"],
        &["runtime", "desired"],
        &["images", "releases"],
        &["mail", "list"],
        &["channels", "list"],
    ];
    for args in commands {
        let invocation = std::iter::once("teammates_admin").chain(args.iter().copied());
        let cli = Cli::try_parse_from(invocation).unwrap();
        let Command::Operator(command) = cli.command else {
            panic!("expected an operator command for {args:?}");
        };
        assert_eq!(
            operate(cli.env, cli.json, command).await,
            Exit::Usage.code()
        );

        let targeted = ["teammates_admin", "--env", "dev", "--json"];
        let cli = Cli::try_parse_from(targeted.into_iter().chain(args.iter().copied())).unwrap();
        assert_eq!(cli.env, Some(Env::Dev));
        assert!(cli.json);
    }
}

#[test]
fn valid_operator_targets_parse_at_the_boundary() {
    let commands: &[&[&str]] = &[
        &["agents", "show", AGENT],
        &["agents", "restart", COMPUTER, "--yes"],
        &[
            "agents",
            "remove",
            COMPUTER,
            "--reason",
            "other",
            "--dry-run",
        ],
        &[
            "agents",
            "create",
            "--owner",
            "person@example.com",
            "--name",
            "Scout",
            "--reason",
            "other",
        ],
        &[
            "brain-migrations",
            "unanswered",
            "1",
            "--internal-api-key-file",
            "key",
        ],
        &["hosts", "show", "host-1"],
        &[
            "hosts",
            "register",
            "host-1",
            "--endpoint",
            "https://host.example.com",
            "--certificate",
            "cert",
            "--yes",
        ],
        &["hosts", "edit", "host-1", "--admitting", "true", "--yes"],
        &["computers", "show", COMPUTER],
        &["computers", "moves", COMPUTER],
        &[
            "computers",
            "move",
            COMPUTER,
            "--to-host",
            COMPUTER,
            "--yes",
        ],
        &["computers", "retry", COMPUTER, "--yes"],
        &["computers", "redeliver", AGENT, "--yes"],
        &["computers", "wake", AGENT, "--yes"],
        &[
            "proxies",
            "import",
            "proxies.txt",
            "--country",
            "US",
            "--dry-run",
        ],
        &["proxies", "drain", "--yes"],
        &["runtime", "set-desired", "newest", "--yes"],
        &[
            "runtime",
            "update",
            "--computer",
            COMPUTER,
            "--request",
            "request.json",
            "--wait",
            "--yes",
        ],
        &["runtime", "status", COMPUTER],
        &["runtime", "abandon", COMPUTER, "--reason", "other", "--yes"],
        &["runtime", "clear-hold", COMPUTER, "--yes"],
        &["images", "status"],
        &[
            "images",
            "publish",
            "--version",
            "macro-box-agent/2026-12-04a",
            "--manifest",
            "files.json",
            "--by",
            "operator",
            "--yes",
        ],
        &["images", "wait-staged", "macro-box-agent/2026-12-04a"],
        &[
            "images",
            "set-desired",
            "agent",
            "macro-box-agent/2026-12-04a",
            "--by",
            "operator",
            "--yes",
        ],
        &["mail", "release", AGENT, "--yes"],
        &["mail", "delete-orphan", "mailbox-1", "--yes"],
        &["channels", "show", "dev5"],
        &["channels", "create", "dev5", "--major", "5", "--yes"],
        &["channels", "edit", "dev5", "--batches", "10,100", "--yes"],
        &["channels", "set-candidate", "dev5", "5.0.0", "--yes"],
        &["channels", "set-target", "dev5", "5.0.0", "--yes"],
        &["channels", "promote", "dev5", "--yes"],
        &[
            "channels",
            "pause",
            "dev5",
            "--reason",
            "investigation",
            "--yes",
        ],
        &["channels", "resume", "dev5", "--yes"],
        &["channels", "pin", COMPUTER, "--channel", "dev5", "--yes"],
        &["channels", "pin", COMPUTER, "--default", "--yes"],
    ];
    for args in commands {
        let invocation = ["teammates_admin", "--env", "dev"];
        if let Err(error) = Cli::try_parse_from(invocation.into_iter().chain(args.iter().copied()))
        {
            panic!("{args:?}: {error}");
        }
    }
}

#[test]
fn malformed_or_ambiguous_targets_are_clap_errors() {
    let commands: &[&[&str]] = &[
        &["agents", "show", "macro|bad"],
        &["agents", "list", "--team", "bad-team"],
        &["agents", "list", "--owner", "bad-owner"],
        &["brain-migrations", "status", AGENT],
        &[
            "hosts",
            "register",
            "host-1",
            "--endpoint",
            "host.example.com",
            "--certificate",
            "cert",
        ],
        &["hosts", "show", "../host"],
        &["computers", "wake", COMPUTER],
        &["computers", "list", "--agent", "bad-agent"],
        &["computers", "move", COMPUTER, "--to-host", "bad-host"],
        &["proxies", "import", "proxies.txt", "--country", "USA"],
        &[
            "runtime",
            "update",
            "--computer",
            "bad-id",
            "--request",
            "request.json",
        ],
        &["images", "wait-staged", "bad-version"],
        &["mail", "release", "bad-agent"],
        &["mail", "delete-orphan", ""],
        &["channels", "show", "../other"],
        &["channels", "create", "dev5", "--major", "65536"],
        &["channels", "set-target", "dev5", "latest"],
        &["channels", "edit", "dev5", "--batches", "10,50"],
        &[
            "channels",
            "pin",
            COMPUTER,
            "--channel",
            "dev5",
            "--default",
        ],
        &["channels", "pin", COMPUTER, "--yes"],
    ];
    for args in commands {
        let invocation = ["teammates_admin", "--env", "dev"];
        assert!(
            Cli::try_parse_from(invocation.into_iter().chain(args.iter().copied())).is_err(),
            "{args:?}",
        );
    }
    assert!(Cli::try_parse_from(["teammates_admin", "--env", "staging", "status"]).is_err());
    assert!(
        Cli::try_parse_from([
            "teammates_admin",
            "--env",
            "dev",
            "channels",
            "list",
            "--env",
            "prod",
        ])
        .is_err()
    );
}

#[cfg(feature = "release")]
#[tokio::test]
async fn runtime_publish_rejects_missing_or_nonproduction_environment_before_loading_config() {
    let args = [
        "teammates_admin",
        "runtime",
        "publish",
        "--source",
        "0f5c7d69c7fc685164701f4ec0a0b9b1768430a6",
        "--drv",
        "/nix/store/runtime.drv",
        "--template-contract",
        "0000000000000000000000000000000000000000000000000000000000000000",
    ];
    for (env, exit) in [
        (None, Exit::Usage),
        (Some(Env::Dev), Exit::Refused),
        (Some(Env::Local), Exit::Refused),
    ] {
        let cli = Cli::try_parse_from(args).unwrap();
        let Command::Operator(command) = cli.command else {
            panic!("expected runtime publish");
        };
        assert_eq!(operate(env, cli.json, command).await, exit.code());
    }
    assert!(Cli::try_parse_from(args.into_iter().chain(["--yes"])).is_ok());
    assert!(Cli::try_parse_from(args.into_iter().chain(["--bundle", "built", "--yes"])).is_ok());
    for index in [4, 6, 8] {
        let mut invalid = args;
        invalid[index] = "invalid";
        assert!(Cli::try_parse_from(invalid).is_err());
    }
}

#[test]
fn confirmation_stops_at_eof_or_a_mismatched_target() {
    for response in ["", "dev5", "dev5 \n", "prod5\n"] {
        let mut diagnostics = Vec::new();
        let error = crate::confirm::prompt(
            response.as_bytes(),
            &mut diagnostics,
            Environment::Develop,
            "Pause rollout",
            "dev5",
        )
        .unwrap_err();
        assert_eq!(error.exit, Exit::NotConfirmed, "{response:?}");
        assert_eq!(
            diagnostics,
            b"[dev] Pause rollout. Type `dev5` to go ahead: "
        );
    }
    crate::confirm::prompt(
        &b"dev5\r\n"[..],
        std::io::sink(),
        Environment::Develop,
        "Pause rollout",
        "dev5",
    )
    .unwrap();
    assert_eq!(
        crate::confirm::confirmed(Environment::Develop, true, "Pause rollout", "dev5").unwrap(),
        "dev5",
    );
}

#[test]
fn scripted_output_contains_one_document_and_no_human_rendering() {
    let context = Context {
        env: Environment::Develop,
        json: true,
    };
    let value = serde_json::json!({"changed": true});
    let mut stdout = Vec::new();
    context
        .write_result(&mut stdout, &value, |_| {
            panic!("JSON does not render human output")
        })
        .unwrap();
    assert_eq!(stdout.last(), Some(&b'\n'));
    assert_eq!(
        serde_json::from_slice::<serde_json::Value>(&stdout).unwrap(),
        value
    );

    let context = Context {
        json: false,
        ..context
    };
    stdout.clear();
    context
        .write_result(&mut stdout, &value, |_| "paused".to_owned())
        .unwrap();
    assert_eq!(stdout, b"paused\n");
}
