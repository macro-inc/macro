use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Mutex;

use clap::Parser as _;
use contacts_core::models::list::{InboxProvider, InboxSource};
use contacts_core::models::messages::ContactConnection;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use uuid::Uuid;

use crate::core::{
    BackfillExecution, BackfillLink, BackfillRequest, ContactsBackfillPublisher,
    ContactsBackfillStore, NoPublisher, Outcome,
};
use crate::inbound::Cli;

use super::{CliIo, run_with_io};

fn macro_id(value: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(value.to_owned()).expect("valid macro id")
}

struct FakeStore {
    links: HashMap<String, BackfillLink>,
    emails: HashMap<Uuid, Vec<String>>,
    lookups: Mutex<usize>,
}

impl FakeStore {
    fn with_user(user: &MacroUserIdStr<'static>, contacts: Vec<&str>) -> (Self, Uuid) {
        let link_id = Uuid::now_v7();
        let mut links = HashMap::new();
        links.insert(
            user.as_ref().to_owned(),
            BackfillLink {
                id: link_id,
                owner: user.clone(),
                inbox_source: InboxSource {
                    owner: user.clone(),
                    link_id,
                    provider: InboxProvider::Gmail,
                },
            },
        );
        let mut emails = HashMap::new();
        emails.insert(
            link_id,
            contacts.into_iter().map(ToOwned::to_owned).collect(),
        );
        (
            Self {
                links,
                emails,
                lookups: Mutex::new(0),
            },
            link_id,
        )
    }

    fn lookup_count(&self) -> usize {
        *self.lookups.lock().expect("lock lookups")
    }
}

impl ContactsBackfillStore for FakeStore {
    async fn fetch_link(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Option<BackfillLink>, Report> {
        *self.lookups.lock().expect("lock lookups") += 1;
        Ok(self.links.get(macro_id.as_ref()).cloned())
    }

    async fn fetch_contact_emails(&self, link_id: Uuid) -> Result<Vec<String>, Report> {
        Ok(self.emails.get(&link_id).cloned().unwrap_or_default())
    }
}

#[derive(Default)]
struct CountingPublisher {
    calls: Mutex<usize>,
}

impl CountingPublisher {
    fn call_count(&self) -> usize {
        *self.calls.lock().expect("lock calls")
    }
}

impl ContactsBackfillPublisher for CountingPublisher {
    async fn enqueue_contact_connections(
        &self,
        _connections: Vec<ContactConnection>,
    ) -> Result<(), Report> {
        *self.calls.lock().expect("lock calls") += 1;
        Ok(())
    }

    async fn record_inbox_contacts(
        &self,
        _inbox: InboxSource,
        _contacts: Vec<MacroUserIdStr<'static>>,
    ) -> Result<(), Report> {
        *self.calls.lock().expect("lock calls") += 1;
        Ok(())
    }
}

#[tokio::test]
async fn execute_refuses_on_non_tty_or_declined_confirmation_without_io_or_email_leak() {
    let user = macro_id("macro|alice@example.com");
    let (store, _) = FakeStore::with_user(&user, vec!["contact@example.com"]);
    let publisher = CountingPublisher::default();
    let request = BackfillRequest {
        environment: Environment::Production,
        database: "macro-db-prod.abc.us-east-1.rds.amazonaws.com:5432/macrodb".to_owned(),
        contacts_queue: "contacts-queue-prod".to_owned(),
    };
    let cli = Cli::try_parse_from([
        "backfill_contacts",
        "--env",
        "prod",
        "--macro-id",
        "macro|alice@example.com",
        "--execute",
        "--json",
    ])
    .expect("parse cli");

    // Non-TTY refuses before prompting or reading.
    let mut non_tty_io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: Cursor::new("yes\n"),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(
        &cli,
        &request,
        std::slice::from_ref(&user),
        &store,
        BackfillExecution::Execute(&publisher),
        true,
        &mut non_tty_io,
    )
    .await
    .expect("run non-tty");
    assert_eq!(outcome, Outcome::Refused);
    assert!(non_tty_io.stdout.is_empty());
    assert_eq!(store.lookup_count(), 0);
    assert_eq!(publisher.call_count(), 0);

    // Interactive EOF refuses before reading or publishing and never prints emails on stderr.
    let mut eof_io = CliIo {
        stdin_is_terminal: true,
        stderr_is_terminal: true,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_with_io(
        &cli,
        &request,
        std::slice::from_ref(&user),
        &store,
        BackfillExecution::Execute(&publisher),
        true,
        &mut eof_io,
    )
    .await
    .expect("run eof");
    assert_eq!(outcome, Outcome::Refused);
    assert!(eof_io.stdout.is_empty());
    let stderr = String::from_utf8(eof_io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("contacts-queue-prod"));
    assert!(!stderr.contains("alice@example.com"), "{stderr}");
    assert!(!stderr.contains("contact@example.com"), "{stderr}");
    assert_eq!(store.lookup_count(), 0);
    assert_eq!(publisher.call_count(), 0);
}

#[tokio::test]
async fn confirmed_execute_publishes_and_keeps_emails_out_of_stderr() {
    let user = macro_id("macro|alice@example.com");
    let (store, link_id) = FakeStore::with_user(&user, vec!["contact@example.com"]);
    let publisher = CountingPublisher::default();
    let request = BackfillRequest {
        environment: Environment::Local,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        contacts_queue: "contacts-queue".to_owned(),
    };
    let cli = Cli::try_parse_from([
        "backfill_contacts",
        "--env",
        "local",
        "--macro-id",
        "macro|alice@example.com",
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
        &request,
        std::slice::from_ref(&user),
        &store,
        BackfillExecution::Execute(&publisher),
        true,
        &mut io,
    )
    .await
    .expect("run confirmed execute");

    assert_eq!(outcome, Outcome::Success);
    assert_eq!(publisher.call_count(), 2);

    let stdout = String::from_utf8(io.stdout).expect("utf-8 stdout");
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid json report");
    assert_eq!(parsed["mode"], "execute");
    assert_eq!(parsed["contacts_published"], 1);
    assert_eq!(parsed["results"][0]["link_id"], link_id.to_string());

    let stderr = String::from_utf8(io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains(&link_id.to_string()), "{stderr}");
    assert!(!stderr.contains("alice@example.com"), "{stderr}");
    assert!(!stderr.contains("contact@example.com"), "{stderr}");
}

#[tokio::test]
async fn dry_run_outputs_json_report_and_sanitized_stderr() {
    let user = macro_id("macro|alice@example.com");
    let (store, _) = FakeStore::with_user(&user, vec!["contact@example.com"]);
    let request = BackfillRequest {
        environment: Environment::Local,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        contacts_queue: "contacts-queue".to_owned(),
    };
    let cli = Cli::try_parse_from([
        "backfill_contacts",
        "--env",
        "local",
        "--macro-id",
        "macro|alice@example.com",
        "--json",
    ])
    .expect("parse cli");

    let mut io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };

    let outcome = run_with_io(
        &cli,
        &request,
        std::slice::from_ref(&user),
        &store,
        BackfillExecution::<NoPublisher>::DryRun,
        true,
        &mut io,
    )
    .await
    .expect("run dry-run");

    assert_eq!(outcome, Outcome::Success);
    let stdout = String::from_utf8(io.stdout).expect("utf-8 stdout");
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid json report");
    assert_eq!(parsed["mode"], "dry-run");
    assert_eq!(parsed["contacts_discovered"], 1);
    assert_eq!(parsed["contacts_published"], 0);

    let stderr = String::from_utf8(io.diagnostics).expect("utf-8 stderr");
    assert!(!stderr.contains("alice@example.com"), "{stderr}");
    assert!(!stderr.contains("contact@example.com"), "{stderr}");
}
