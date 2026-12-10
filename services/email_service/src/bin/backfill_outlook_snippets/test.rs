use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Mutex;

use clap::Parser as _;
use macro_env::Environment;
use rootcause::{Report, report};
use uuid::Uuid;

use crate::core::{
    BackfillMode, BackfillRequest, Concurrency, LinkSelection, Outcome, OutlookSnippetStore,
    SnippetUpdate, StoredMessage, parse_concurrency,
};
use crate::inbound::Cli;

use super::{CliIo, run_with_io};

#[derive(Default)]
struct FakeStore {
    links: Vec<Uuid>,
    messages_by_link: HashMap<Uuid, Vec<StoredMessage>>,
    fail_links: HashMap<Uuid, &'static str>,
    calls: Mutex<usize>,
}

impl FakeStore {
    fn call_count(&self) -> usize {
        *self.calls.lock().expect("lock calls")
    }
}

impl OutlookSnippetStore for FakeStore {
    async fn list_outlook_links(&self, requested: Option<&[Uuid]>) -> Result<Vec<Uuid>, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        Ok(match requested {
            None => self.links.clone(),
            Some(ids) => ids.to_vec(),
        })
    }

    async fn fetch_message_page(
        &self,
        link_id: Uuid,
        after_provider_id: &str,
        _limit: i64,
    ) -> Result<Vec<StoredMessage>, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        if let Some(msg) = self.fail_links.get(&link_id) {
            return Err(report!("{msg}"));
        }
        let rows = self
            .messages_by_link
            .get(&link_id)
            .cloned()
            .unwrap_or_default();
        Ok(rows
            .into_iter()
            .filter(|row| row.provider_id.as_str() > after_provider_id)
            .collect())
    }

    async fn apply_snippet_updates(&self, updates: &[SnippetUpdate]) -> Result<u64, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        Ok(updates.len() as u64)
    }
}

fn stale_message(provider_id: &str) -> StoredMessage {
    StoredMessage {
        id: Uuid::now_v7(),
        provider_id: provider_id.to_owned(),
        subject: Some("RE: Hello".to_owned()),
        body_html_sanitized: None,
        body_text: Some(
            "Me too\n\nOn Tue, Oct 20, 2026 at 3:00 PM Riley <riley@example.com> wrote:\n> Old"
                .to_owned(),
        ),
        snippet: Some("Old quoted preview".to_owned()),
    }
}

#[tokio::test]
async fn execute_refuses_on_non_tty_or_declined_confirmation_without_running() {
    let link_id = Uuid::now_v7();
    let store = FakeStore::default();
    let request = BackfillRequest {
        environment: Environment::Production,
        mode: BackfillMode::Execute,
        database: "macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb".to_owned(),
        concurrency: parse_concurrency("2").expect("two"),
        fail_on_stale: false,
    };
    let cli = Cli::try_parse_from([
        "backfill_outlook_snippets",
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
        &store,
        true,
        &mut non_tty_io,
    )
    .await
    .expect("run non-tty");
    assert_eq!(outcome, Outcome::Refused);
    assert!(non_tty_io.stdout.is_empty());
    assert_eq!(store.call_count(), 0);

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
        &store,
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
    assert_eq!(store.call_count(), 0);
}

#[tokio::test]
async fn confirmed_execute_and_partial_failure_render_reports_and_exit_outcomes() {
    let ok_link = Uuid::now_v7();
    let failed_link = Uuid::now_v7();
    let mut store = FakeStore::default();
    store
        .messages_by_link
        .insert(ok_link, vec![stale_message("msg-1")]);
    store
        .fail_links
        .insert(failed_link, "reading Outlook messages timed out");

    let request = BackfillRequest {
        environment: Environment::Local,
        mode: BackfillMode::Execute,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        concurrency: Concurrency::ONE,
        fail_on_stale: false,
    };
    let cli = Cli::try_parse_from([
        "backfill_outlook_snippets",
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
        &store,
        true,
        &mut io,
    )
    .await
    .expect("run confirmed execute");

    assert_eq!(outcome, Outcome::PartialFailure);

    let stdout = String::from_utf8(io.stdout).expect("utf-8 stdout");
    assert_eq!(stdout.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(parsed["mode"], "execute");
    assert_eq!(parsed["total_stale_snippets"], 1);
    assert_eq!(parsed["total_updated_snippets"], 1);
    assert_eq!(parsed["failures"][0], failed_link.to_string());

    let stderr = String::from_utf8(io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("1 links failed"), "{stderr}");
    assert!(stderr.contains(&failed_link.to_string()), "{stderr}");
}

#[tokio::test]
async fn dry_run_defaults_to_exit_0_and_fail_on_stale_exits_stale() {
    let link_id = Uuid::now_v7();
    let mut store = FakeStore {
        links: vec![link_id],
        ..FakeStore::default()
    };
    store
        .messages_by_link
        .insert(link_id, vec![stale_message("msg-1")]);

    let default_cli =
        Cli::try_parse_from(["backfill_outlook_snippets", "--env", "local", "--json"])
            .expect("parse dry-run cli");
    let mut default_io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(
        &default_cli,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::DryRun,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: false,
        },
        LinkSelection::All,
        &store,
        true,
        &mut default_io,
    )
    .await
    .expect("run dry-run");
    assert_eq!(outcome, Outcome::Success);
    assert!(default_io.diagnostics.is_empty());

    let verify_cli = Cli::try_parse_from([
        "backfill_outlook_snippets",
        "--env",
        "local",
        "--fail-on-stale",
        "--json",
    ])
    .expect("parse verify cli");
    let mut verify_io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(
        &verify_cli,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::DryRun,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: true,
        },
        LinkSelection::All,
        &store,
        true,
        &mut verify_io,
    )
    .await
    .expect("run fail-on-stale");
    assert_eq!(outcome, Outcome::StaleSnippetsFound);
    let stderr = String::from_utf8(verify_io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("1 Outlook snippets are stale"), "{stderr}");
}
