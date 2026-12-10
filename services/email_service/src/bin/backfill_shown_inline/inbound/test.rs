use super::*;
use clap::{CommandFactory, error::ErrorKind};

#[test]
fn validates_clap_grammar() {
    Cli::command().debug_assert();
}

#[test]
fn previews_unless_told_to_execute_and_confirms_unattended_writes_only_with_yes() {
    let preview = Cli::try_parse_from(["backfill_shown_inline", "--env", "dev", "--json"])
        .expect("valid preview");
    assert!(matches!(preview.env.into(), Environment::Develop));
    assert_eq!(preview.mode(), Mode::DryRun);
    assert!(!preview.needs_confirmation());
    assert_eq!(preview.batch_size, 200);

    let write = Cli::try_parse_from(["backfill_shown_inline", "--env", "prod", "--execute"])
        .expect("valid interactive write");
    assert!(matches!(write.env.into(), Environment::Production));
    assert_eq!(write.mode(), Mode::Execute);
    assert!(write.needs_confirmation());

    let approved = Cli::try_parse_from([
        "backfill_shown_inline",
        "--env",
        "local",
        "--execute",
        "--yes",
        "--after",
        "00000000-0000-0000-0000-000000000001",
        "--batch-size",
        "1000",
        "--max-batches",
        "3",
    ])
    .expect("valid unattended write");
    assert!(!approved.needs_confirmation());
    assert_eq!(approved.batch_size, MAX_BATCH_SIZE);
    assert_eq!(approved.max_batches.map(NonZeroU32::get), Some(3));
    assert_eq!(approved.tunnel_port, None);

    let tunnelled = Cli::try_parse_from([
        "backfill_shown_inline",
        "--env",
        "dev",
        "--tunnel-port",
        "18041",
    ])
    .expect("valid tunnelled preview");
    assert_eq!(tunnelled.tunnel_port.map(NonZeroU16::get), Some(18041));

    for args in [
        vec!["backfill_shown_inline"],
        vec!["backfill_shown_inline", "--env", "dev", "--yes"],
        vec!["backfill_shown_inline", "--env", "dev", "--batch-size", "0"],
        vec![
            "backfill_shown_inline",
            "--env",
            "dev",
            "--batch-size",
            "1001",
        ],
        vec![
            "backfill_shown_inline",
            "--env",
            "dev",
            "--max-batches",
            "0",
        ],
        vec![
            "backfill_shown_inline",
            "--env",
            "dev",
            "--after",
            "not-a-uuid",
        ],
        vec!["backfill_shown_inline", "--env", "staging"],
        vec![
            "backfill_shown_inline",
            "--env",
            "dev",
            "--tunnel-port",
            "0",
        ],
        vec![
            "backfill_shown_inline",
            "--env",
            "dev",
            "--tunnel-port",
            "65536",
        ],
    ] {
        let error = Cli::try_parse_from(&args).expect_err("invalid arguments");
        assert_ne!(error.kind(), ErrorKind::DisplayHelp, "{args:?}");
    }
}

#[test]
fn confirmation_needs_the_exact_word() {
    for (answer, confirmed) in [
        ("yes\n", true),
        ("yes\r\n", true),
        ("y\n", false),
        ("YES\n", false),
        ("", false),
    ] {
        let mut prompt = Vec::new();
        assert_eq!(
            confirm(
                answer.as_bytes(),
                &mut prompt,
                Environment::Production,
                "db.example",
                "macrodb",
                None
            ),
            confirmed,
            "{answer:?}"
        );
        assert!(
            String::from_utf8(prompt)
                .expect("utf-8")
                .contains("db.example/macrodb")
        );
    }
}

#[test]
fn confirmation_names_the_deployment_host_and_the_tunnel_it_goes_through() {
    let mut prompt = Vec::new();
    assert!(confirm(
        "yes\n".as_bytes(),
        &mut prompt,
        Environment::Develop,
        "macro-db-dev.example.us-east-1.rds.amazonaws.com",
        "macrodb",
        Some("127.0.0.1:18041"),
    ));
    let prompt = String::from_utf8(prompt).expect("utf-8");
    assert!(prompt.contains(" dev "), "{prompt}");
    assert!(
        prompt.contains(
            "(macro-db-dev.example.us-east-1.rds.amazonaws.com/macrodb through 127.0.0.1:18041)"
        ),
        "{prompt}"
    );
}

#[test]
fn json_summary_is_one_line_with_the_resume_cursor() {
    let summary = Summary {
        mode: Some(Mode::Execute),
        batches: 2,
        scanned: 400,
        pending: 30,
        filled: 29,
        skipped: 1,
        complete: false,
        next_after: Some(Uuid::nil()),
    };
    let mut output = Vec::new();
    write_summary(&mut output, true, &summary).expect("summary written");
    let output = String::from_utf8(output).expect("utf-8");
    assert_eq!(output.lines().count(), 1);
    let value: serde_json::Value = serde_json::from_str(&output).expect("json");
    assert_eq!(value["mode"], "execute");
    assert_eq!(value["filled"], 29);
    assert_eq!(value["next_after"], Uuid::nil().to_string());

    let mut text = Vec::new();
    write_summary(&mut text, false, &summary).expect("summary written");
    assert!(
        String::from_utf8(text)
            .expect("utf-8")
            .contains(&format!("--after {}", Uuid::nil()))
    );
}
