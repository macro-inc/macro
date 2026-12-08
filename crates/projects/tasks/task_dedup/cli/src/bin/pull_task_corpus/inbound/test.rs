use clap::CommandFactory as _;

use super::*;

#[test]
fn clap_accepts_complete_recency_or_typed_explicit_selection() {
    Cli::command().debug_assert();

    let recent = Cli::try_parse_from([
        "pull",
        "--env",
        "local",
        "--out-title-only",
        "titles.json",
        "--out-with-body",
        "bodies.json",
    ])
    .expect("recent pull");
    assert!(matches!(
        recent.selection().expect("selection"),
        Selection::Recent { .. }
    ));

    let explicit = Cli::try_parse_from([
        "pull",
        "--env",
        "prod",
        "--id",
        "legacy-id",
        "--id",
        "other-id",
        "--out",
        "vetted.json",
        "--json",
    ])
    .expect("explicit pull");
    assert!(explicit.json);
    let Selection::VettedIds { ids, out } = explicit.selection().expect("selection") else {
        panic!("explicit selection expected");
    };
    assert_eq!(
        ids.iter().map(DocumentId::as_str).collect::<Vec<_>>(),
        ["legacy-id", "other-id"]
    );
    assert_eq!(out, PathBuf::from("vetted.json"));
}

#[test]
fn clap_rejects_incomplete_mixed_or_invalid_options() {
    for args in [
        &["pull", "--id", "task", "--out", "out.json"][..],
        &["pull", "prod", "--id", "task", "--out", "out.json"],
        &["pull", "--env", "prod", "--id", "task"],
        &["pull", "--env", "prod", "--out", "out.json"],
        &["pull", "--env", "prod", "--out-title-only", "out.json"],
        &[
            "pull", "--env", "prod", "--id", " padded", "--out", "out.json",
        ],
        &[
            "pull",
            "--env",
            "prod",
            "--id",
            "task",
            "--out",
            "out.json",
            "--out-with-body",
            "bodies.json",
        ],
        &[
            "pull",
            "--env",
            "prod",
            "--id",
            "task",
            "--out",
            "out.json",
            "--concurrency",
            "0",
        ],
    ] {
        assert!(Cli::try_parse_from(args).is_err(), "{args:?}");
    }
}

#[test]
fn json_reports_fixture_paths_and_counts_without_content() {
    for (report, expected) in [
        (
            Report::Explicit {
                requested: 2,
                corpus: CorpusFile {
                    path: "vetted.json".into(),
                    tasks: 1,
                },
            },
            serde_json::json!({"mode": "explicit", "requested": 2, "corpus": {"path": "vetted.json", "tasks": 1}}),
        ),
        (
            Report::Recent {
                scanned: 3,
                dropped: 1,
                title_only: CorpusFile {
                    path: "titles.json".into(),
                    tasks: 1,
                },
                with_body: CorpusFile {
                    path: "bodies.json".into(),
                    tasks: 1,
                },
            },
            serde_json::json!({
                "mode": "recent", "scanned": 3, "dropped": 1,
                "title_only": {"path": "titles.json", "tasks": 1},
                "with_body": {"path": "bodies.json", "tasks": 1},
            }),
        ),
    ] {
        let mut stdout = Vec::new();
        write_report(&mut stdout, true, &report).expect("JSON report");
        assert!(stdout.ends_with(b"\n"));
        assert_eq!(stdout.split(|byte| *byte == b'\n').count(), 2);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&stdout).expect("one JSON document"),
            expected
        );
    }
}

#[cfg(unix)]
#[test]
fn json_rejects_non_utf8_paths_before_writing_fixtures() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt as _;

    let mut args = ["pull", "--env", "dev", "--json", "--id", "task", "--out"]
        .map(OsString::from)
        .to_vec();
    args.push(OsString::from_vec(vec![0xff]));
    let cli = Cli::try_parse_from(args).expect("parse path as OS string");
    assert!(cli.selection().is_err());
}
