use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Mutex;

use clap::Parser as _;
use email_core::mailbox::reimport::{LinkOutcome, ReimportMode};
use macro_env::Environment;
use rootcause::{Report, report};
use uuid::Uuid;

use crate::core::{
    Concurrency, LinkSelection, Outcome, OutlookReimportRunner, ReimportRequest, parse_concurrency,
};
use crate::inbound::Cli;

use super::{CliIo, run_with_io};

#[derive(Default)]
struct FakeRunner {
    all_links: Vec<Uuid>,
    outcomes: HashMap<Uuid, Result<LinkOutcome, &'static str>>,
    calls: Mutex<usize>,
}

impl FakeRunner {
    fn call_count(&self) -> usize {
        *self.calls.lock().expect("lock calls")
    }
}

impl OutlookReimportRunner for FakeRunner {
    async fn resolve_links(&self, requested: Option<Vec<Uuid>>) -> Result<Vec<Uuid>, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        Ok(requested.unwrap_or_else(|| self.all_links.clone()))
    }

    async fn run_reimport(
        &self,
        links: Vec<Uuid>,
        _concurrency: Concurrency,
        _mode: ReimportMode,
    ) -> Vec<(Uuid, Result<LinkOutcome, Report>)> {
        *self.calls.lock().expect("lock calls") += 1;
        links
            .into_iter()
            .map(|id| {
                let outcome = match self.outcomes.get(&id) {
                    Some(Ok(outcome)) => Ok(*outcome),
                    Some(Err(msg)) => Err(report!("{msg}")),
                    None => Ok(LinkOutcome::Planned),
                };
                (id, outcome)
            })
            .collect()
    }
}

#[tokio::test]
async fn execute_refuses_on_non_tty_or_declined_confirmation_without_running() {
    let link_id = Uuid::now_v7();
    let runner = FakeRunner::default();
    let request = ReimportRequest {
        environment: Environment::Production,
        mode: ReimportMode::Apply,
        database: "macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb".to_owned(),
        concurrency: parse_concurrency("2").expect("two"),
    };
    let cli = Cli::try_parse_from([
        "reimport_outlook_folders",
        "--env",
        "prod",
        "--link-id",
        &link_id.to_string(),
        "--concurrency",
        "2",
        "--execute",
        "--json",
    ])
    .expect("parse cli");

    let mut non_tty_io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: Cursor::new("yes\n"),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(
        &cli,
        request.clone(),
        LinkSelection::Ids(vec![link_id]),
        &runner,
        true,
        &mut non_tty_io,
    )
    .await
    .expect("run non-tty");
    assert_eq!(outcome, Outcome::Refused);
    assert!(non_tty_io.stdout.is_empty());
    assert_eq!(runner.call_count(), 0);

    let mut eof_io = CliIo {
        stdin_is_terminal: true,
        stderr_is_terminal: true,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(
        &cli,
        request,
        LinkSelection::Ids(vec![link_id]),
        &runner,
        true,
        &mut eof_io,
    )
    .await
    .expect("run eof");
    assert_eq!(outcome, Outcome::Refused);
    assert!(eof_io.stdout.is_empty());
    let stderr = String::from_utf8(eof_io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("1 link ID"), "{stderr}");
    assert!(stderr.contains("concurrency 2"), "{stderr}");
    assert!(
        stderr.contains("macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb"),
        "{stderr}"
    );
    assert_eq!(runner.call_count(), 0);
}

#[tokio::test]
async fn confirmed_execute_and_partial_failure_render_reports_and_exit_outcomes() {
    let ok_link = Uuid::now_v7();
    let failed_link = Uuid::now_v7();
    let mut runner = FakeRunner::default();
    runner.outcomes.insert(ok_link, Ok(LinkOutcome::Reimported));
    runner
        .outcomes
        .insert(failed_link, Err("mailbox persistence is unavailable"));

    let request = ReimportRequest {
        environment: Environment::Local,
        mode: ReimportMode::Apply,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        concurrency: Concurrency::ONE,
    };
    let cli = Cli::try_parse_from([
        "reimport_outlook_folders",
        "--env",
        "local",
        "--link-id",
        &format!("{ok_link},{failed_link}"),
        "--execute",
        "--json",
    ])
    .expect("parse cli");

    let mut io = CliIo {
        stdin_is_terminal: true,
        stderr_is_terminal: true,
        input: Cursor::new("yes\n"),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };

    let outcome = run_with_io(
        &cli,
        request,
        LinkSelection::Ids(vec![ok_link, failed_link]),
        &runner,
        true,
        &mut io,
    )
    .await
    .expect("run confirmed execute");

    assert_eq!(outcome, Outcome::PartialFailure);
    assert_eq!(runner.call_count(), 2);

    let stdout = String::from_utf8(io.stdout).expect("utf-8 stdout");
    assert_eq!(stdout.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(parsed["mode"], "execute");
    assert_eq!(parsed["outcomes"]["reimported"], 1);
    assert_eq!(parsed["failures"][0], failed_link.to_string());

    let stderr = String::from_utf8(io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("1 links failed"), "{stderr}");
    assert!(stderr.contains(&failed_link.to_string()), "{stderr}");
}

#[tokio::test]
async fn dry_run_lists_all_links_and_outputs_json_report() {
    let link_id = Uuid::now_v7();
    let mut runner = FakeRunner {
        all_links: vec![link_id],
        ..FakeRunner::default()
    };
    runner.outcomes.insert(link_id, Ok(LinkOutcome::Planned));

    let request = ReimportRequest {
        environment: Environment::Local,
        mode: ReimportMode::Verify,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        concurrency: Concurrency::ONE,
    };
    let cli = Cli::try_parse_from(["reimport_outlook_folders", "--env", "local", "--json"])
        .expect("parse cli");

    let mut io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };

    let outcome = run_with_io(&cli, request, LinkSelection::All, &runner, true, &mut io)
        .await
        .expect("run dry-run");

    assert_eq!(outcome, Outcome::Success);
    let stdout = String::from_utf8(io.stdout).expect("utf-8 stdout");
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(parsed["mode"], "dry-run");
    assert_eq!(parsed["total_links"], 1);
    assert_eq!(parsed["outcomes"]["planned"], 1);
}
