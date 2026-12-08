use super::*;
use clap::{CommandFactory as _, error::ErrorKind};

#[test]
fn clap_grammar_and_explicit_apply() {
    Cli::command().debug_assert();

    let preview = Cli::try_parse_from([
        "scan",
        "--env",
        "dev",
        "--state-file",
        "scan state.json",
        "--yes",
        "--json",
    ])
    .expect("preview");
    assert_eq!(preview.env, Deployment::Dev);
    assert_eq!(preview.state_file, PathBuf::from("scan state.json"));
    assert!(!preview.apply);
    assert!(preview.json);
    assert_eq!(preview.options().page_size, DEFAULT_PAGE_SIZE);

    let apply = Cli::try_parse_from([
        "scan",
        "--env",
        "prod",
        "--state-file",
        "/tmp/apply.json",
        "--apply",
        "--after",
        "database:row:cell",
        "--page-size",
        "2000",
        "--max-queue-depth",
        "0",
    ])
    .expect("apply");
    assert_eq!(apply.env, Deployment::Prod);
    assert!(apply.apply);
    assert_eq!(apply.after.as_deref(), Some("database:row:cell"));
    assert_eq!(apply.options().page_size.get(), 2_000);
    assert_eq!(apply.options().max_queue_depth, 0);
}

#[test]
fn clap_refuses_invalid_and_conflicting_arguments() {
    for args in [&["--state-file", "state.json"][..], &["--env", "dev"]] {
        assert_eq!(
            Cli::try_parse_from(["scan"].into_iter().chain(args.iter().copied()))
                .expect_err("required argument")
                .kind(),
            ErrorKind::MissingRequiredArgument
        );
    }
    for (extra, expected) in [
        (&["--env", "prod"][..], ErrorKind::ArgumentConflict),
        (&["--state-file", "other.json"], ErrorKind::ArgumentConflict),
        (&["--execute"], ErrorKind::UnknownArgument),
        (&["--after", ""], ErrorKind::ValueValidation),
        (&["--after", "abc\nxyz"], ErrorKind::ValueValidation),
        (&["--page-size", "2001"], ErrorKind::ValueValidation),
        (&["--page-size", "0"], ErrorKind::ValueValidation),
        (&["--max-queue-depth", "100000"], ErrorKind::ValueValidation),
        (&["--per-second", "0"], ErrorKind::ValueValidation),
    ] {
        assert_eq!(
            Cli::try_parse_from(
                ["scan", "--env", "dev", "--state-file", "state.json"]
                    .into_iter()
                    .chain(extra.iter().copied())
            )
            .expect_err("invalid arguments")
            .kind(),
            expected
        );
    }
    for value in [
        "",
        "-",
        ".",
        "..",
        "/",
        "dir/",
        "dir/.",
        "state.lock",
        "a\0b",
    ] {
        assert!(
            Cli::try_parse_from(["scan", "--env", "dev", "--state-file", value]).is_err(),
            "accepted invalid path {value:?}"
        );
    }
    assert_eq!(
        Cli::try_parse_from(["scan", "--env", "local", "--state-file", "state.json"])
            .expect_err("local is unsupported")
            .kind(),
        ErrorKind::InvalidValue
    );
}

#[test]
fn apply_preflight_checks_both_terminals_and_honors_yes() {
    let args = ["scan", "--env", "prod", "--state-file", "state.json"];
    let apply = Cli::try_parse_from(args.into_iter().chain(["--apply"])).expect("apply");
    for (stdin, stderr) in [(false, false), (false, true), (true, false)] {
        assert!(apply.preflight(stdin, stderr, []).is_err());
    }
    assert!(apply.preflight(true, true, []).is_ok());

    let approved =
        Cli::try_parse_from(args.into_iter().chain(["--apply", "--yes"])).expect("approval");
    assert!(approved.preflight(false, false, []).is_ok());
    assert!(
        approved
            .preflight(false, false, ["DATABASE_URL".into()])
            .is_err()
    );
    let preview = Cli::try_parse_from(args).expect("preview");
    assert!(preview.preflight(false, false, []).is_ok());
}

#[test]
fn confirmation_requires_the_complete_environment_specific_answer() {
    for (environment, response, approved) in [
        (Environment::Production, "prod enqueue orphans\n", true),
        (Environment::Production, "prod enqueue orphans", false),
        (Environment::Production, "y\n", false),
        (Environment::Production, "", false),
        (Environment::Develop, "y\r\n", true),
        (Environment::Develop, "no\n", false),
    ] {
        assert_eq!(
            confirm(response.as_bytes(), Vec::new(), environment, "db"),
            approved
        );
    }
}

#[test]
fn apply_announcement_reports_the_target_without_a_prompt() {
    let mut stderr = Vec::new();
    write_apply_target(&mut stderr, Environment::Production, "primary").expect("announcement");
    let output = String::from_utf8(stderr).expect("announcement text");

    assert!(output.contains("prod at primary/macrodb"));
    assert!(output.contains("released_email_attachment_documents"));
    assert_eq!(output.lines().count(), 1);
}

#[test]
fn json_summary_is_one_document_and_uses_a_separate_stream_from_the_prompt() {
    let mut stderr = Vec::new();
    assert!(confirm(
        &b"y\n"[..],
        &mut stderr,
        Environment::Develop,
        "db"
    ));
    let diagnostics = String::from_utf8(stderr).expect("prompt");
    assert!(diagnostics.contains("in dev at db/macrodb"));
    assert!(diagnostics.contains("released_email_attachment_documents"));
    assert!(diagnostics.contains("moves unadopted attachments to Trash"));

    let mut stdout = Vec::new();
    let progress = ScanProgress::start(false, Some("entity".to_owned()));
    write_summary(&mut stdout, &progress, true).expect("write JSON summary");
    let output = String::from_utf8(stdout).expect("JSON text");
    assert!(output.ends_with('\n'));
    assert_eq!(output.lines().count(), 1);
    let json: serde_json::Value = serde_json::from_str(&output).expect("summary JSON");
    assert_eq!(
        json,
        serde_json::json!({
            "apply": false,
            "after": "entity",
            "pages": 0,
            "finished": false,
            "counts": {
                "source_not_from_import": 0,
                "orphans": 0,
                "mailbox_gone": 0,
                "mailbox_recreated": 0,
                "thread_gone": 0,
                "message_gone": 0,
                "attachment_replaced": 0,
                "enqueued": 0,
                "already_queued": 0,
                "would_trash": 0,
                "would_keep_adopted": 0,
                "would_keep_in_trash": 0,
                "would_skip": 0
            }
        })
    );
}

#[test]
fn exit_status_distinguishes_failure_and_refusal() {
    assert_eq!(ExitCode::from(Outcome::Success), ExitCode::SUCCESS);
    assert_eq!(ExitCode::from(Outcome::Failed), ExitCode::FAILURE);
    assert_eq!(ExitCode::from(Outcome::Refused), ExitCode::from(3));
}
