use std::io::{self, Cursor, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use clap::{CommandFactory, Parser};

use crate::core::target::{GMAIL_TEST_DOMAIN, RawStackConfig, ScenarioGuard, resolve_stack_target};
use crate::entity::EntityCommand;
use crate::entity::gmail::GmailCommand;
use crate::entity::scenario::ScenarioCommand;
use crate::outbound::telemetry;

use super::{Cli, Outcome, confirm_mutation};

#[test]
fn clap_command_debug_assert_passes() {
    Cli::command().debug_assert();
}

#[test]
fn parse_yes_flag_before_and_after_subcommands() {
    let before = Cli::try_parse_from([
        "seed_cli",
        "--yes",
        "scenario",
        "apply",
        "--file",
        "seed/scenarios/team-perms.json",
    ])
    .unwrap();
    assert!(before.yes);

    let after = Cli::try_parse_from([
        "seed_cli",
        "scenario",
        "apply",
        "--file",
        "seed/scenarios/team-perms.json",
        "--yes",
    ])
    .unwrap();
    assert!(after.yes);

    let between =
        Cli::try_parse_from(["seed_cli", "scenario", "--yes", "local-e2e-smoke"]).unwrap();
    assert!(between.yes);
}

#[test]
fn parse_scenario_subcommands_and_conflicts() {
    let apply = Cli::try_parse_from([
        "seed_cli",
        "scenario",
        "apply",
        "--file",
        "seed/scenarios/team-perms.json",
        "--force",
    ])
    .unwrap();
    match &apply.command {
        EntityCommand::Scenario(args) => match &args.command {
            ScenarioCommand::Apply(a) => {
                assert_eq!(a.file, PathBuf::from("seed/scenarios/team-perms.json"));
                assert!(a.force);
            }
            other => panic!("expected Apply, got {other:?}"),
        },
        other => panic!("expected Scenario, got {other:?}"),
    }
    assert_eq!(apply.command.scenario_guard(), ScenarioGuard::LocalSeed);
    assert!(
        apply
            .command
            .mutation_action()
            .unwrap()
            .contains("DROP SCHEMA public CASCADE")
    );

    let reset_file = Cli::try_parse_from([
        "seed_cli",
        "scenario",
        "reset",
        "--file",
        "seed/scenarios/team-perms.json",
    ])
    .unwrap();
    assert_eq!(
        reset_file.command.scenario_guard(),
        ScenarioGuard::LocalSeed
    );
    assert!(reset_file.command.mutation_action().is_some());

    let reset_all = Cli::try_parse_from(["seed_cli", "scenario", "reset", "--all"]).unwrap();
    assert_eq!(reset_all.command.scenario_guard(), ScenarioGuard::LocalSeed);
    assert!(reset_all.command.mutation_action().is_some());

    // Neither --file nor --all must fail at clap boundary (exit code 2).
    assert!(Cli::try_parse_from(["seed_cli", "scenario", "reset"]).is_err());
    // Both --file and --all must conflict at clap boundary.
    assert!(
        Cli::try_parse_from([
            "seed_cli",
            "scenario",
            "reset",
            "--file",
            "seed/scenarios/team-perms.json",
            "--all"
        ])
        .is_err()
    );

    let smoke = Cli::try_parse_from(["seed_cli", "scenario", "local-e2e-smoke"]).unwrap();
    assert_eq!(smoke.command.scenario_guard(), ScenarioGuard::LocalE2eSeed);
    assert!(smoke.command.mutation_action().is_some());

    let matrix = Cli::try_parse_from([
        "seed_cli",
        "scenario",
        "matrix",
        "--file",
        "seed/scenarios/team-perms.json",
        "--expected-only",
    ])
    .unwrap();
    assert_eq!(matrix.command.scenario_guard(), ScenarioGuard::None);
    assert!(matrix.command.mutation_action().is_none());

    let status = Cli::try_parse_from(["seed_cli", "scenario", "status"]).unwrap();
    assert_eq!(status.command.scenario_guard(), ScenarioGuard::None);
    assert!(status.command.mutation_action().is_none());
}

#[test]
fn parse_gmail_subcommands_enforces_test_account_and_local_webhook() {
    let test_account = format!("fixture-10k{GMAIL_TEST_DOMAIN}");
    let seed = Cli::try_parse_from([
        "seed_cli",
        "gmail",
        "seed",
        "--account",
        &test_account,
        "--count",
        "25",
    ])
    .unwrap();
    match &seed.command {
        EntityCommand::Gmail(args) => {
            assert!(args.mutation_prompt().is_some());
            match &args.command {
                GmailCommand::Seed(s) => {
                    assert_eq!(s.account.as_str(), test_account);
                    assert_eq!(s.count, 25);
                }
                other => panic!("expected Seed, got {other:?}"),
            }
        }
        other => panic!("expected Gmail, got {other:?}"),
    }

    let reset =
        Cli::try_parse_from(["seed_cli", "gmail", "reset", "--account", &test_account]).unwrap();
    match &reset.command {
        EntityCommand::Gmail(args) => assert!(args.mutation_prompt().is_some()),
        other => panic!("expected Gmail, got {other:?}"),
    }

    let status =
        Cli::try_parse_from(["seed_cli", "gmail", "status", "--account", &test_account]).unwrap();
    match &status.command {
        EntityCommand::Gmail(args) => assert!(args.mutation_prompt().is_none()),
        other => panic!("expected Gmail, got {other:?}"),
    }

    let forward = Cli::try_parse_from([
        "seed_cli",
        "gmail",
        "forward",
        "--target",
        "http://email-service:8080/gmail/webhook",
        "--subscription",
        "projects/macro-email-testing/subscriptions/gmail-local-watch-test",
    ])
    .unwrap();
    match &forward.command {
        EntityCommand::Gmail(args) => {
            assert!(args.mutation_prompt().is_some());
            match &args.command {
                GmailCommand::Forward(f) => {
                    assert_eq!(f.target.as_str(), "http://email-service:8080/gmail/webhook");
                }
                other => panic!("expected Forward, got {other:?}"),
            }
        }
        other => panic!("expected Gmail, got {other:?}"),
    }

    // Reject non-test Gmail accounts at clap boundary.
    assert!(
        Cli::try_parse_from([
            "seed_cli",
            "gmail",
            "reset",
            "--account",
            "alice@example.com",
        ])
        .is_err()
    );
    // Reject non-local webhook targets at clap boundary.
    assert!(
        Cli::try_parse_from([
            "seed_cli",
            "gmail",
            "forward",
            "--target",
            "https://email.example.com/gmail/webhook",
        ])
        .is_err()
    );
    // Reject zero concurrency.
    assert!(
        Cli::try_parse_from([
            "seed_cli",
            "gmail",
            "seed",
            "--account",
            &test_account,
            "--concurrency",
            "0",
        ])
        .is_err()
    );
}

#[test]
fn parse_rejects_malformed_ids_emails_and_zero_bounds() {
    assert!(
        Cli::try_parse_from([
            "seed_cli",
            "channel",
            "create",
            "--channel-owner",
            "not-a-macro-id",
            "--channel-type",
            "public",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "seed_cli",
            "channel",
            "create",
            "--channel-owner",
            "macro|alice@example.com",
            "--channel-type",
            "public",
            "--channel-members",
            "macro|bob@example.com,bad-member",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "seed_cli",
            "channel-message",
            "create",
            "--channel-id",
            "00000000-0000-0000-0000-000000000000",
            "--sender-id",
            "not-a-macro-id",
            "--content",
            "hi",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "seed_cli",
            "document",
            "create",
            "--owner",
            "not-a-macro-id",
            "--file-path",
            "/tmp/a.pdf",
            "--document-name",
            "Doc",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "seed_cli",
            "email",
            "bulk-generate",
            "--user-id",
            "u1",
            "--email-address",
            "not-an-email",
        ])
        .is_err()
    );
    assert!(
        Cli::try_parse_from([
            "seed_cli",
            "email",
            "bulk-generate",
            "--user-id",
            "u1",
            "--email-address",
            "alice@example.com",
            "--max-messages-per-thread",
            "0",
        ])
        .is_err()
    );
    assert!(Cli::try_parse_from(["seed_cli", "email", "seed", "--concurrency", "0"]).is_err());
}

#[test]
fn every_database_mutating_command_requires_confirmation_and_rejects_prod_targets() {
    let mutating_invocations: &[&[&str]] = &[
        &["seed_cli", "user", "create", "--email", "alice@example.com"],
        &[
            "seed_cli",
            "user",
            "bulk-create",
            "--file-path",
            "users.csv",
        ],
        &[
            "seed_cli",
            "channel",
            "create",
            "--channel-owner",
            "macro|alice@example.com",
            "--channel-type",
            "public",
        ],
        &[
            "seed_cli",
            "channel",
            "seed",
            "--user-id",
            "macro|alice@example.com",
        ],
        &[
            "seed_cli",
            "channel-message",
            "create",
            "--channel-id",
            "00000000-0000-0000-0000-000000000000",
            "--sender-id",
            "macro|alice@example.com",
            "--content",
            "hi",
        ],
        &["seed_cli", "channel-message", "seed"],
        &[
            "seed_cli",
            "document",
            "create",
            "--owner",
            "macro|alice@example.com",
            "--file-path",
            "/tmp/doc.pdf",
            "--document-name",
            "Doc",
        ],
        &[
            "seed_cli",
            "document",
            "seed",
            "--user-id",
            "macro|alice@example.com",
        ],
        &["seed_cli", "email", "seed"],
        &["seed_cli", "scenario", "local-e2e-smoke"],
        &[
            "seed_cli",
            "scenario",
            "apply",
            "--file",
            "seed/scenarios/team-perms.json",
        ],
        &["seed_cli", "scenario", "reset", "--all"],
    ];

    let prod_config = RawStackConfig {
        environment: Some("local".to_owned()),
        database_url: "postgres://user:secret@macro-db-prod.example.com:5432/macrodb".to_owned(),
        fusionauth_base_url: "http://localhost:9011".to_owned(),
        local_aws_url: Some("http://localhost:4566".to_owned()),
        sync_service_url: None,
        lexical_service_url: None,
        proxy_port: None,
        local_seed: Some("true".to_owned()),
        local_e2e_seed: Some("true".to_owned()),
    };

    for argv in mutating_invocations {
        let cli = Cli::try_parse_from(*argv)
            .unwrap_or_else(|err| panic!("failed to parse {argv:?}: {err}"));
        assert!(
            cli.command.mutation_action().is_some(),
            "expected mutation confirmation for {argv:?}"
        );
        assert!(
            resolve_stack_target(&prod_config, cli.command.scenario_guard()).is_err(),
            "expected prod DB refusal for {argv:?}"
        );
    }
}

#[test]
fn confirmation_approves_with_yes_flag_even_non_interactively() {
    let mut input = Cursor::new(b"");
    let mut stderr = Vec::new();
    assert!(confirm_mutation(
        true,
        false,
        &mut input,
        &mut stderr,
        "apply scenario",
        "db=postgres://user@localhost:5432/macrodb",
    ));
    assert!(stderr.is_empty());
}

#[test]
fn confirmation_refuses_non_interactive_without_yes_flag() {
    let mut input = Cursor::new(b"yes\n");
    let mut stderr = Vec::new();
    assert!(!confirm_mutation(
        false,
        false,
        &mut input,
        &mut stderr,
        "reset scenario",
        "db=postgres://user@localhost:5432/macrodb",
    ));
    let output = String::from_utf8(stderr).unwrap();
    assert!(output.contains("non-interactive"));
    assert!(output.contains("--yes"));
    assert!(output.contains("reset scenario"));
    assert!(output.contains("localhost:5432/macrodb"));
}

#[test]
fn confirmation_interactive_accepts_yes_and_rejects_no_and_eof() {
    for accepted in ["yes\n", "y\n", "YES\r\n"] {
        let mut input = Cursor::new(accepted.as_bytes());
        let mut stderr = Vec::new();
        assert!(
            confirm_mutation(
                false,
                true,
                &mut input,
                &mut stderr,
                "seed channels",
                "db=postgres://user@localhost:5432/macrodb",
            ),
            "expected {accepted:?} to be accepted"
        );
        let prompt = String::from_utf8(stderr).unwrap();
        assert!(prompt.contains("seed channels"));
        assert!(prompt.contains("localhost:5432/macrodb"));
    }

    for rejected in ["", "no\n", "\n", "yes", "maybe\n"] {
        let mut input = Cursor::new(rejected.as_bytes());
        let mut stderr = Vec::new();
        assert!(
            !confirm_mutation(
                false,
                true,
                &mut input,
                &mut stderr,
                "seed channels",
                "db=postgres://user@localhost:5432/macrodb",
            ),
            "expected {rejected:?} to be refused"
        );
        let output = String::from_utf8(stderr).unwrap();
        assert!(output.contains("Refused"));
    }
}

#[test]
fn outcome_maps_to_expected_exit_codes() {
    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::from(0));
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::from(1));
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}

#[derive(Clone, Default)]
struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

impl Write for SharedBuffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn telemetry_subscriber_writes_diagnostics_to_configured_writer() {
    let buffer = SharedBuffer::default();
    let capture = buffer.clone();
    let subscriber = telemetry::subscriber(tracing_subscriber::EnvFilter::new("info"), move || {
        capture.clone()
    });

    tracing::subscriber::with_default(subscriber, || {
        tracing::info!("diagnostic line for stderr");
    });

    let captured = String::from_utf8(buffer.0.lock().unwrap().clone()).unwrap();
    assert!(captured.contains("diagnostic line for stderr"));
}
