use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Mutex;

use clap::Parser as _;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use uuid::Uuid;

use crate::core::{
    BackfillMode, BackfillRequest, Concurrency, FullRecomputeResult, Outcome, SignalBackfillStore,
    UserSelection, parse_concurrency,
};
use crate::inbound::Cli;

use super::{CliIo, run_with_io};

fn sample_user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{email}")).expect("valid macro user id")
}

#[derive(Default)]
struct FakeStore {
    all_users: Vec<MacroUserIdStr<'static>>,
    links_by_user: HashMap<MacroUserIdStr<'static>, Vec<Uuid>>,
    mismatched_by_link: HashMap<Uuid, u64>,
    set_true_by_link: HashMap<Uuid, u64>,
    recompute_by_link: HashMap<Uuid, FullRecomputeResult>,
    fail_links: HashMap<Uuid, &'static str>,
    calls: Mutex<usize>,
}

impl FakeStore {
    fn call_count(&self) -> usize {
        *self.calls.lock().expect("lock calls")
    }
}

impl SignalBackfillStore for FakeStore {
    async fn list_all_macro_ids(&self) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        Ok(self.all_users.clone())
    }

    async fn list_links_for_macro_id(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Uuid>, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        let owned = MacroUserIdStr::try_from(macro_id.as_ref().to_owned()).expect("valid id");
        Ok(self.links_by_user.get(&owned).cloned().unwrap_or_default())
    }

    async fn verify_link(&self, link_id: Uuid) -> Result<u64, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        if let Some(msg) = self.fail_links.get(&link_id) {
            return Err(report!("{msg}"));
        }
        Ok(self.mismatched_by_link.get(&link_id).copied().unwrap_or(0))
    }

    async fn set_true_only_link(&self, link_id: Uuid) -> Result<u64, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        if let Some(msg) = self.fail_links.get(&link_id) {
            return Err(report!("{msg}"));
        }
        Ok(self.set_true_by_link.get(&link_id).copied().unwrap_or(0))
    }

    async fn full_recompute_link(&self, link_id: Uuid) -> Result<FullRecomputeResult, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        if let Some(msg) = self.fail_links.get(&link_id) {
            return Err(report!("{msg}"));
        }
        Ok(self
            .recompute_by_link
            .get(&link_id)
            .copied()
            .unwrap_or_default())
    }
}

#[tokio::test]
async fn execute_refuses_on_non_tty_or_declined_confirmation_without_running_or_leaking_emails() {
    let alice = sample_user("alice-secret@example.com");
    let store = FakeStore::default();
    let request = BackfillRequest {
        environment: Environment::Production,
        mode: BackfillMode::FullRecompute,
        database: "macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb".to_owned(),
        concurrency: parse_concurrency("2").expect("two"),
        fail_on_stale: false,
    };
    let cli = Cli::try_parse_from([
        "backfill_signal_flags",
        "--env",
        "prod",
        "--macro-id",
        alice.as_ref(),
        "--concurrency",
        "2",
        "--execute",
        "--full-recompute",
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
        UserSelection::Ids(vec![alice.clone()]),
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
        UserSelection::Ids(vec![alice]),
        &store,
        true,
        &mut eof_io,
    )
    .await
    .expect("run eof");
    assert_eq!(outcome, Outcome::Refused);
    assert!(eof_io.stdout.is_empty());
    let stderr = String::from_utf8(eof_io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("1 macro ID"), "{stderr}");
    assert!(stderr.contains("full-recompute"), "{stderr}");
    assert!(stderr.contains("concurrency 2"), "{stderr}");
    assert!(
        stderr.contains("macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb"),
        "{stderr}"
    );
    assert!(!stderr.contains("alice-secret@example.com"), "{stderr}");
    assert_eq!(store.call_count(), 0);
}

#[tokio::test]
async fn confirmed_execute_and_partial_failure_render_report_without_echoing_emails_to_stderr() {
    let ok_user = sample_user("ok-user@example.com");
    let failed_user = sample_user("failed-user@example.com");
    let ok_link = Uuid::now_v7();
    let failed_link = Uuid::now_v7();

    let mut store = FakeStore::default();
    store.links_by_user.insert(ok_user.clone(), vec![ok_link]);
    store
        .links_by_user
        .insert(failed_user.clone(), vec![failed_link]);
    store.recompute_by_link.insert(
        ok_link,
        FullRecomputeResult {
            cleared_threads: 4,
            flagged_threads: 3,
        },
    );
    store
        .fail_links
        .insert(failed_link, "clearing signal flags timed out");

    let request = BackfillRequest {
        environment: Environment::Local,
        mode: BackfillMode::FullRecompute,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        concurrency: Concurrency::ONE,
        fail_on_stale: false,
    };
    let cli = Cli::try_parse_from([
        "backfill_signal_flags",
        "--env",
        "local",
        "--macro-id",
        &format!("{},{}", ok_user.as_ref(), failed_user.as_ref()),
        "--execute",
        "--full-recompute",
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
        UserSelection::Ids(vec![ok_user.clone(), failed_user.clone()]),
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
    assert_eq!(parsed["mode"], "full-recompute");
    assert_eq!(parsed["total_cleared_threads"], 4);
    assert_eq!(parsed["total_flagged_threads"], 3);
    assert_eq!(parsed["failed_users"], 1);
    assert_eq!(parsed["results"][0]["macro_id"], ok_user.as_ref());
    assert_eq!(parsed["results"][1]["macro_id"], failed_user.as_ref());
    assert_eq!(parsed["results"][1]["status"], "failed");

    let stderr = String::from_utf8(io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("1 users failed"), "{stderr}");
    assert!(!stderr.contains("ok-user@example.com"), "{stderr}");
    assert!(!stderr.contains("failed-user@example.com"), "{stderr}");
}

#[tokio::test]
async fn dry_run_defaults_to_exit_0_and_fail_on_stale_exits_discrepancies_found() {
    let alice = sample_user("alice@example.com");
    let link_id = Uuid::now_v7();
    let mut store = FakeStore {
        all_users: vec![alice.clone()],
        ..FakeStore::default()
    };
    store.links_by_user.insert(alice, vec![link_id]);
    store.mismatched_by_link.insert(link_id, 6);

    let default_cli = Cli::try_parse_from(["backfill_signal_flags", "--env", "local", "--json"])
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
            mode: BackfillMode::Verify,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: false,
        },
        UserSelection::All,
        &store,
        true,
        &mut default_io,
    )
    .await
    .expect("run dry-run");
    assert_eq!(outcome, Outcome::Success);
    assert!(default_io.diagnostics.is_empty());

    let verify_cli = Cli::try_parse_from([
        "backfill_signal_flags",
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
            mode: BackfillMode::Verify,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::ONE,
            fail_on_stale: true,
        },
        UserSelection::All,
        &store,
        true,
        &mut verify_io,
    )
    .await
    .expect("run fail-on-stale");
    assert_eq!(outcome, Outcome::DiscrepanciesFound);
    let stderr = String::from_utf8(verify_io.diagnostics).expect("utf-8 stderr");
    assert!(
        stderr.contains("6 threads disagree with the signal heuristic"),
        "{stderr}"
    );
    assert!(!stderr.contains("alice@example.com"), "{stderr}");
}
