use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Mutex;

use clap::Parser as _;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use uuid::Uuid;

use crate::core::{
    BackfillMode, BackfillRequest, CalendarFlagBackfillStore, Concurrency, Outcome, UserSelection,
    parse_concurrency,
};
use crate::inbound::Cli;

use super::{CliIo, run_with_io};

fn macro_id(value: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(value.to_owned()).expect("valid macro user id")
}

#[derive(Default)]
struct FakeStore {
    all_users: Vec<MacroUserIdStr<'static>>,
    links_by_user: HashMap<MacroUserIdStr<'static>, Vec<Uuid>>,
    unflagged_by_link: HashMap<Uuid, u64>,
    fail_links: HashMap<Uuid, &'static str>,
    calls: Mutex<usize>,
    write_calls: Mutex<usize>,
}

impl FakeStore {
    fn call_count(&self) -> usize {
        *self.calls.lock().expect("lock calls")
    }

    fn write_call_count(&self) -> usize {
        *self.write_calls.lock().expect("lock write_calls")
    }
}

impl CalendarFlagBackfillStore for FakeStore {
    async fn list_all_macro_ids(&self) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        Ok(self.all_users.clone())
    }

    async fn list_link_ids_for_macro_id(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<Uuid>, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        let owned = MacroUserIdStr::try_from(macro_id.as_ref().to_owned()).expect("owned macro id");
        Ok(self.links_by_user.get(&owned).cloned().unwrap_or_default())
    }

    async fn count_unflagged_calendar_threads(&self, link_id: Uuid) -> Result<u64, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        if let Some(msg) = self.fail_links.get(&link_id) {
            return Err(report!("{msg}"));
        }
        Ok(self.unflagged_by_link.get(&link_id).copied().unwrap_or(0))
    }

    async fn flag_calendar_threads(&self, link_id: Uuid) -> Result<u64, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        *self.write_calls.lock().expect("lock write_calls") += 1;
        if let Some(msg) = self.fail_links.get(&link_id) {
            return Err(report!("{msg}"));
        }
        Ok(self.unflagged_by_link.get(&link_id).copied().unwrap_or(0))
    }
}

#[tokio::test]
async fn execute_refuses_on_non_tty_or_declined_confirmation_without_running_or_leaking_email() {
    let user = macro_id("macro|alice@example.com");
    let store = FakeStore::default();
    let request = BackfillRequest {
        environment: Environment::Production,
        mode: BackfillMode::Execute,
        database: "macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb".to_owned(),
        concurrency: parse_concurrency("2").expect("two"),
    };
    let cli = Cli::try_parse_from([
        "backfill_calendar_flags",
        "--env",
        "prod",
        "--macro-id",
        "macro|alice@example.com",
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
        UserSelection::Ids(vec![user.clone()]),
        &store,
        true,
        &mut non_tty_io,
    )
    .await
    .expect("run non-tty");
    assert_eq!(outcome, Outcome::Refused);
    assert!(non_tty_io.stdout.is_empty());
    assert_eq!(store.call_count(), 0);
    let non_tty_stderr = String::from_utf8(non_tty_io.diagnostics).expect("utf-8 stderr");
    assert!(
        !non_tty_stderr.contains("alice@example.com"),
        "{non_tty_stderr}"
    );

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
        UserSelection::Ids(vec![user]),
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
    assert!(stderr.contains("concurrency 2"), "{stderr}");
    assert!(
        stderr.contains("macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb"),
        "{stderr}"
    );
    assert!(!stderr.contains("alice@example.com"), "{stderr}");
    assert_eq!(store.call_count(), 0);
}

#[tokio::test]
async fn confirmed_execute_and_partial_failure_keep_macro_ids_out_of_stderr() {
    let ok_user = macro_id("macro|alice@example.com");
    let failed_user = macro_id("macro|bob@example.com");
    let ok_link = Uuid::now_v7();
    let failed_link = Uuid::now_v7();

    let mut store = FakeStore::default();
    store.links_by_user.insert(ok_user.clone(), vec![ok_link]);
    store
        .links_by_user
        .insert(failed_user.clone(), vec![failed_link]);
    store.unflagged_by_link.insert(ok_link, 3);
    store.fail_links.insert(
        failed_link,
        "flagging calendar attachment threads timed out",
    );

    let request = BackfillRequest {
        environment: Environment::Local,
        mode: BackfillMode::Execute,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        concurrency: Concurrency::DEFAULT,
    };
    let cli = Cli::try_parse_from([
        "backfill_calendar_flags",
        "--env",
        "local",
        "--macro-id",
        "macro|alice@example.com,macro|bob@example.com",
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
        UserSelection::Ids(vec![ok_user.clone(), failed_user.clone()]),
        &store,
        true,
        &mut io,
    )
    .await
    .expect("run confirmed execute");

    assert_eq!(outcome, Outcome::PartialFailure);
    assert_eq!(store.write_call_count(), 2);

    let stdout = String::from_utf8(io.stdout).expect("utf-8 stdout");
    assert_eq!(stdout.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(parsed["mode"], "execute");
    assert_eq!(parsed["total_users"], 2);
    assert_eq!(parsed["succeeded_users"], 1);
    assert_eq!(parsed["failed_users"], 1);
    assert_eq!(parsed["total_flagged_threads"], 3);
    assert_eq!(parsed["results"][0]["macro_id"], ok_user.to_string());
    assert_eq!(parsed["results"][1]["macro_id"], failed_user.to_string());
    assert_eq!(parsed["results"][1]["status"], "failed");

    let stderr = String::from_utf8(io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("1 user failed"), "{stderr}");
    assert!(!stderr.contains("alice@example.com"), "{stderr}");
    assert!(!stderr.contains("bob@example.com"), "{stderr}");
}

#[tokio::test]
async fn dry_run_scans_without_writes_and_keeps_stderr_clean() {
    let user = macro_id("macro|alice@example.com");
    let link_id = Uuid::now_v7();
    let mut store = FakeStore {
        all_users: vec![user.clone()],
        ..FakeStore::default()
    };
    store.links_by_user.insert(user.clone(), vec![link_id]);
    store.unflagged_by_link.insert(link_id, 4);

    let cli = Cli::try_parse_from(["backfill_calendar_flags", "--env", "local", "--json"])
        .expect("parse dry-run cli");
    let mut io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };

    let outcome = run_with_io(
        &cli,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::DryRun,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            concurrency: Concurrency::DEFAULT,
        },
        UserSelection::All,
        &store,
        true,
        &mut io,
    )
    .await
    .expect("run dry-run");

    assert_eq!(outcome, Outcome::Success);
    assert_eq!(store.write_call_count(), 0);
    assert!(io.diagnostics.is_empty());

    let stdout = String::from_utf8(io.stdout).expect("utf-8 stdout");
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(parsed["mode"], "dry-run");
    assert_eq!(parsed["total_unflagged_threads"], 4);
    assert_eq!(parsed["total_flagged_threads"], 0);
}
