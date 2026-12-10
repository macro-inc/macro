use std::collections::HashMap;
use std::io::Cursor;
use std::sync::Mutex;

use bytes::Bytes;
use chrono::Utc;
use clap::Parser as _;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use uuid::Uuid;

use crate::core::{
    AttachmentBackfillStore, BackfillMode, BackfillRequest, DssAttachmentUploader, DssUploadError,
    GmailAccessToken, GmailAttachmentSource, GmailDownloadError, Outcome, PendingAttachment,
    UploadConcurrency, parse_upload_concurrency,
};
use crate::inbound::Cli;

use super::{CliIo, ExecutePorts, run_dry_run_with_io, run_execute_with_io};

fn sample_user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{email}")).expect("valid macro user id")
}

#[derive(Default)]
struct FakeStore {
    pending: HashMap<MacroUserIdStr<'static>, Vec<PendingAttachment>>,
    calls: Mutex<usize>,
}

impl FakeStore {
    fn call_count(&self) -> usize {
        *self.calls.lock().expect("lock calls")
    }
}

impl AttachmentBackfillStore for FakeStore {
    async fn fetch_pending_attachments(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<PendingAttachment>, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        let owned = MacroUserIdStr::try_from(macro_id.as_ref().to_owned()).expect("valid id");
        Ok(self.pending.get(&owned).cloned().unwrap_or_default())
    }

    async fn attachment_exists_in_dss(
        &self,
        _link_id: Uuid,
        _attachment_db_id: Uuid,
    ) -> Result<bool, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        Ok(false)
    }
}

#[derive(Default)]
struct FakeGmail {
    fail_users: HashMap<MacroUserIdStr<'static>, &'static str>,
    calls: Mutex<usize>,
}

impl FakeGmail {
    fn call_count(&self) -> usize {
        *self.calls.lock().expect("lock calls")
    }
}

impl GmailAttachmentSource for FakeGmail {
    async fn acquire_access_token(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<GmailAccessToken, Report> {
        *self.calls.lock().expect("lock calls") += 1;
        let owned = MacroUserIdStr::try_from(macro_id.as_ref().to_owned()).expect("valid id");
        if let Some(msg) = self.fail_users.get(&owned) {
            return Err(report!("{msg}"));
        }
        Ok(GmailAccessToken::try_new("test-token".to_owned()).expect("valid token"))
    }

    async fn download_attachment(
        &self,
        _access_token: &GmailAccessToken,
        _attachment: &PendingAttachment,
    ) -> Result<Bytes, GmailDownloadError> {
        *self.calls.lock().expect("lock calls") += 1;
        Ok(Bytes::from_static(b"attachment-bytes"))
    }
}

#[derive(Default)]
struct FakeDss {
    calls: Mutex<usize>,
}

impl FakeDss {
    fn call_count(&self) -> usize {
        *self.calls.lock().expect("lock calls")
    }
}

impl DssAttachmentUploader for FakeDss {
    async fn upload_attachment(
        &self,
        _macro_id: &MacroUserIdStr<'_>,
        _attachment: &PendingAttachment,
        _bytes: Bytes,
    ) -> Result<(), DssUploadError> {
        *self.calls.lock().expect("lock calls") += 1;
        Ok(())
    }
}

#[tokio::test]
async fn execute_refuses_on_non_tty_or_declined_confirmation_without_touching_ports_or_leaking_emails()
 {
    let alice = sample_user("alice-secret@example.com");
    let store = FakeStore::default();
    let gmail = FakeGmail::default();
    let dss = FakeDss::default();

    let request = BackfillRequest {
        environment: Environment::Production,
        mode: BackfillMode::Execute,
        database: "macro-db-prod.example.com:5432/macrodb".to_owned(),
        dss_url: "https://gateway.macro.com/dss".to_owned(),
        fusionauth_base_url: Some("https://auth.example.com".to_owned()),
        upload_concurrency: parse_upload_concurrency("8").expect("eight"),
    };
    let cli = Cli::try_parse_from([
        "backfill_gmail_attachments",
        "--env",
        "prod",
        "--macro-id",
        alice.as_ref(),
        "--upload-concurrency",
        "8",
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
    let outcome = run_execute_with_io(
        &cli,
        request.clone(),
        vec![alice.clone()],
        ExecutePorts {
            store: &store,
            gmail: &gmail,
            dss: &dss,
        },
        true,
        &mut non_tty_io,
    )
    .await
    .expect("run non-tty");
    assert_eq!(outcome, Outcome::Refused);
    assert!(non_tty_io.stdout.is_empty());
    assert_eq!(store.call_count(), 0);
    assert_eq!(gmail.call_count(), 0);
    assert_eq!(dss.call_count(), 0);

    let mut eof_io = CliIo {
        stdin_is_terminal: true,
        stderr_is_terminal: true,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let outcome = run_execute_with_io(
        &cli,
        request,
        vec![alice],
        ExecutePorts {
            store: &store,
            gmail: &gmail,
            dss: &dss,
        },
        true,
        &mut eof_io,
    )
    .await
    .expect("run eof");
    assert_eq!(outcome, Outcome::Refused);
    assert!(eof_io.stdout.is_empty());
    let stderr = String::from_utf8(eof_io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("1 macro ID"), "{stderr}");
    assert!(
        stderr.contains("macro-db-prod.example.com:5432/macrodb"),
        "{stderr}"
    );
    assert!(stderr.contains("https://gateway.macro.com/dss"), "{stderr}");
    assert!(stderr.contains("https://auth.example.com"), "{stderr}");
    assert!(!stderr.contains("alice-secret@example.com"), "{stderr}");
    assert_eq!(store.call_count(), 0);
    assert_eq!(gmail.call_count(), 0);
    assert_eq!(dss.call_count(), 0);
}

#[tokio::test]
async fn dry_run_and_confirmed_execute_render_json_without_echoing_emails_to_stderr() {
    let ok_user = sample_user("ok-user@example.com");
    let fail_user = sample_user("fail-user@example.com");

    let mut store = FakeStore::default();
    store.pending.insert(
        ok_user.clone(),
        vec![PendingAttachment {
            link_id: Uuid::now_v7(),
            attachment_db_id: Uuid::now_v7(),
            email_provider_id: "msg-1".to_owned(),
            provider_attachment_id: "att-1".to_owned(),
            mime_type: "application/pdf".to_owned(),
            filename: Some("ok.pdf".to_owned()),
            internal_date_ts: Utc::now(),
        }],
    );
    store.pending.insert(
        fail_user.clone(),
        vec![PendingAttachment {
            link_id: Uuid::now_v7(),
            attachment_db_id: Uuid::now_v7(),
            email_provider_id: "msg-2".to_owned(),
            provider_attachment_id: "att-2".to_owned(),
            mime_type: "application/pdf".to_owned(),
            filename: Some("fail.pdf".to_owned()),
            internal_date_ts: Utc::now(),
        }],
    );

    let dry_cli = Cli::try_parse_from([
        "backfill_gmail_attachments",
        "--env",
        "local",
        "--macro-id",
        ok_user.as_ref(),
        "--json",
    ])
    .expect("parse dry-run cli");
    let mut dry_io = CliIo {
        stdin_is_terminal: false,
        stderr_is_terminal: false,
        input: Cursor::new(""),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let dry_outcome = run_dry_run_with_io(
        &dry_cli,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::DryRun,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            dss_url: "http://localhost:8086".to_owned(),
            fusionauth_base_url: None,
            upload_concurrency: UploadConcurrency::DEFAULT,
        },
        vec![ok_user.clone()],
        &store,
        &mut dry_io,
    )
    .await
    .expect("run dry-run");
    assert_eq!(dry_outcome, Outcome::Success);
    assert!(dry_io.diagnostics.is_empty());
    let dry_json: serde_json::Value =
        serde_json::from_slice(&dry_io.stdout).expect("valid dry-run json");
    assert_eq!(dry_json["mode"], "dry-run");
    assert_eq!(dry_json["total_pending_attachments"], 1);
    assert_eq!(dry_json["total_uploaded_attachments"], 0);

    let mut gmail = FakeGmail::default();
    gmail.fail_users.insert(
        fail_user.clone(),
        "FusionAuth user lookup failed with HTTP 404",
    );
    let dss = FakeDss::default();

    let exec_cli = Cli::try_parse_from([
        "backfill_gmail_attachments",
        "--env",
        "local",
        "--macro-id",
        &format!("{},{}", ok_user.as_ref(), fail_user.as_ref()),
        "--execute",
        "--json",
    ])
    .expect("parse exec cli");
    let mut exec_io = CliIo {
        stdin_is_terminal: true,
        stderr_is_terminal: true,
        input: Cursor::new("yes\n"),
        stdout: Vec::new(),
        diagnostics: Vec::new(),
    };
    let exec_outcome = run_execute_with_io(
        &exec_cli,
        BackfillRequest {
            environment: Environment::Local,
            mode: BackfillMode::Execute,
            database: "127.0.0.1:5432/macrodb".to_owned(),
            dss_url: "http://localhost:8086".to_owned(),
            fusionauth_base_url: Some("http://127.0.0.1:9011".to_owned()),
            upload_concurrency: UploadConcurrency::DEFAULT,
        },
        vec![ok_user.clone(), fail_user.clone()],
        ExecutePorts {
            store: &store,
            gmail: &gmail,
            dss: &dss,
        },
        true,
        &mut exec_io,
    )
    .await
    .expect("run confirmed execute");

    assert_eq!(exec_outcome, Outcome::PartialFailure);
    let stdout = String::from_utf8(exec_io.stdout).expect("utf-8 stdout");
    assert_eq!(stdout.lines().count(), 1);
    let parsed: serde_json::Value = serde_json::from_str(&stdout).expect("valid json");
    assert_eq!(parsed["mode"], "execute");
    assert_eq!(parsed["total_uploaded_attachments"], 1);
    assert_eq!(parsed["failed_users"], 1);
    assert_eq!(parsed["results"][0]["macro_id"], ok_user.as_ref());
    assert_eq!(parsed["results"][1]["macro_id"], fail_user.as_ref());

    let stderr = String::from_utf8(exec_io.diagnostics).expect("utf-8 stderr");
    assert!(stderr.contains("1 user(s)"), "{stderr}");
    assert!(!stderr.contains("ok-user@example.com"), "{stderr}");
    assert!(!stderr.contains("fail-user@example.com"), "{stderr}");
}
