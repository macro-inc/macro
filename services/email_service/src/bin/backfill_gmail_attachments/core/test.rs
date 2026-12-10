use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::sync::Mutex;

use bytes::Bytes;
use chrono::Utc;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::{Report, report};
use uuid::Uuid;

use super::*;

fn sample_user(email: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{email}")).expect("valid macro user id")
}

fn sample_attachment(id: Uuid, provider_id: &str) -> PendingAttachment {
    PendingAttachment {
        link_id: Uuid::now_v7(),
        attachment_db_id: id,
        email_provider_id: format!("msg-{provider_id}"),
        provider_attachment_id: format!("att-{provider_id}"),
        mime_type: "application/pdf".to_owned(),
        filename: Some(format!("doc-{provider_id}.pdf")),
        internal_date_ts: Utc::now(),
    }
}

#[derive(Default)]
struct FakeStore {
    pending_by_user: HashMap<MacroUserIdStr<'static>, Vec<PendingAttachment>>,
    fail_fetch_users: HashMap<MacroUserIdStr<'static>, &'static str>,
    existing_in_dss: HashSet<Uuid>,
    fail_exists_attachments: HashMap<Uuid, &'static str>,
    exists_calls: Mutex<usize>,
}

impl AttachmentBackfillStore for FakeStore {
    async fn fetch_pending_attachments(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<Vec<PendingAttachment>, Report> {
        let owned = MacroUserIdStr::try_from(macro_id.as_ref().to_owned()).expect("valid id");
        if let Some(msg) = self.fail_fetch_users.get(&owned) {
            return Err(report!("{msg}"));
        }
        Ok(self
            .pending_by_user
            .get(&owned)
            .cloned()
            .unwrap_or_default())
    }

    async fn attachment_exists_in_dss(
        &self,
        _link_id: Uuid,
        attachment_db_id: Uuid,
    ) -> Result<bool, Report> {
        *self.exists_calls.lock().expect("lock exists_calls") += 1;
        if let Some(msg) = self.fail_exists_attachments.get(&attachment_db_id) {
            return Err(report!("{msg}"));
        }
        Ok(self.existing_in_dss.contains(&attachment_db_id))
    }
}

#[derive(Default)]
struct FakeGmail {
    fail_token_users: HashMap<MacroUserIdStr<'static>, &'static str>,
    download_results: HashMap<Uuid, Result<Bytes, u16>>,
    fail_downloads: HashMap<Uuid, &'static str>,
    token_calls: Mutex<usize>,
    downloaded_ids: Mutex<Vec<Uuid>>,
}

impl GmailAttachmentSource for FakeGmail {
    async fn acquire_access_token(
        &self,
        macro_id: &MacroUserIdStr<'_>,
    ) -> Result<GmailAccessToken, Report> {
        *self.token_calls.lock().expect("lock token_calls") += 1;
        let owned = MacroUserIdStr::try_from(macro_id.as_ref().to_owned()).expect("valid id");
        if let Some(msg) = self.fail_token_users.get(&owned) {
            return Err(report!("{msg}"));
        }
        Ok(GmailAccessToken::try_new("fake-access-token".to_owned()).expect("valid token"))
    }

    async fn download_attachment(
        &self,
        _access_token: &GmailAccessToken,
        attachment: &PendingAttachment,
    ) -> Result<Bytes, GmailDownloadError> {
        self.downloaded_ids
            .lock()
            .expect("lock downloaded_ids")
            .push(attachment.attachment_db_id);
        if let Some(msg) = self.fail_downloads.get(&attachment.attachment_db_id) {
            return Err(GmailDownloadError::Failed(report!("{msg}")));
        }
        match self.download_results.get(&attachment.attachment_db_id) {
            Some(Ok(bytes)) => Ok(bytes.clone()),
            Some(Err(status_code)) => Err(GmailDownloadError::Skipped {
                status_code: *status_code,
            }),
            None => Ok(Bytes::from_static(b"pdf-bytes")),
        }
    }
}

#[derive(Default)]
struct FakeDss {
    skip_attachments: HashMap<Uuid, &'static str>,
    fail_attachments: HashMap<Uuid, &'static str>,
    uploaded: Mutex<Vec<Uuid>>,
}

impl DssAttachmentUploader for FakeDss {
    async fn upload_attachment(
        &self,
        _macro_id: &MacroUserIdStr<'_>,
        attachment: &PendingAttachment,
        _bytes: Bytes,
    ) -> Result<(), DssUploadError> {
        if let Some(reason) = self.skip_attachments.get(&attachment.attachment_db_id) {
            return Err(DssUploadError::Skipped { reason });
        }
        if let Some(msg) = self.fail_attachments.get(&attachment.attachment_db_id) {
            return Err(DssUploadError::Failed(report!("{msg}")));
        }
        self.uploaded
            .lock()
            .expect("lock uploaded")
            .push(attachment.attachment_db_id);
        Ok(())
    }
}

#[test]
fn upload_concurrency_enforces_bounds_and_default() {
    assert_eq!(UploadConcurrency::DEFAULT.get(), DEFAULT_UPLOAD_CONCURRENCY);
    assert_eq!(parse_upload_concurrency("1").expect("min").get(), 1);
    assert_eq!(
        parse_upload_concurrency("100").expect("max").get(),
        MAX_UPLOAD_CONCURRENCY
    );
    assert!(parse_upload_concurrency("0").is_err());
    assert!(parse_upload_concurrency("101").is_err());
    assert!(parse_upload_concurrency("abc").is_err());

    assert_eq!(
        resolve_upload_concurrency(None, None)
            .expect("default")
            .get(),
        10
    );
    assert_eq!(
        resolve_upload_concurrency(None, Some("25"))
            .expect("from env")
            .get(),
        25
    );
    assert_eq!(
        resolve_upload_concurrency(
            Some(parse_upload_concurrency("4").expect("four")),
            Some("25")
        )
        .expect("cli wins")
        .get(),
        4
    );
    assert_eq!(
        resolve_upload_concurrency(None, Some("0")),
        Err(ConfigError::InvalidUploadConcurrencyEnv)
    );
    assert_eq!(
        resolve_upload_concurrency(None, Some("101")),
        Err(ConfigError::InvalidUploadConcurrencyEnv)
    );
}

#[test]
fn resolve_macro_ids_deduplicates_and_rejects_empty_or_invalid_without_echoing() {
    let alice = sample_user("alice@example.com");
    let bob = sample_user("bob@example.com");

    assert_eq!(
        resolve_macro_ids(&[alice.clone(), bob.clone(), alice.clone()], None).expect("dedup cli"),
        vec![alice.clone(), bob.clone()]
    );
    assert_eq!(
        resolve_macro_ids(
            &[],
            Some("macro|alice@example.com, macro|bob@example.com, macro|alice@example.com")
        )
        .expect("parse env"),
        vec![alice, bob]
    );
    assert_eq!(
        resolve_macro_ids(&[], None),
        Err(ConfigError::MissingMacroIds)
    );
    assert_eq!(
        resolve_macro_ids(&[], Some("   ")),
        Err(ConfigError::MissingMacroIds)
    );

    let err = resolve_macro_ids(
        &[],
        Some("macro|alice@example.com,secret-bad-email@example.com"),
    )
    .expect_err("reject invalid env entry");
    assert_eq!(err, ConfigError::InvalidMacroIdInEnv { position: 2 });
    assert!(!err.to_string().contains("secret-bad-email"));
}

#[test]
fn validates_ambient_environment_and_process_overrides() {
    assert!(validate_ambient_environment(Environment::Local, None).is_ok());
    assert!(validate_ambient_environment(Environment::Local, Some("local")).is_ok());
    assert!(validate_ambient_environment(Environment::Develop, Some("dev")).is_ok());
    assert!(validate_ambient_environment(Environment::Production, Some("prod")).is_ok());

    assert!(validate_ambient_environment(Environment::Develop, Some("prod")).is_err());
    assert!(validate_ambient_environment(Environment::Production, Some("staging")).is_err());

    assert!(validate_process_overrides([OsString::from("DATABASE_URL")]).is_ok());
    for forbidden in [
        "PGHOST",
        "PGPASSWORD",
        "PGPASSFILE",
        "LOG_SENSITIVE_BODIES",
        "OVERRIDE_GMAIL_API_URL",
        "OVERRIDE_GOOGLE_OAUTH_TOKEN_URL",
        "OVERRIDE_GOOGLE_PEOPLE_API_URL",
        "OVERRIDE_GOOGLE_OAUTH_CERTS_URL",
    ] {
        assert!(
            validate_process_overrides([OsString::from(forbidden)]).is_err(),
            "{forbidden}"
        );
    }
}

#[test]
fn validates_postgres_url_strictly_and_redacts_credentials() {
    let local = parse_postgres_url(
        Environment::Local,
        "postgres://localuser:super-secret@127.0.0.1:5439/macrodb?sslmode=disable",
    )
    .expect("valid local db url");
    assert_eq!(local.sanitized_display(), "127.0.0.1:5439/macrodb");
    let debug = format!("{local:?}");
    assert!(!debug.contains("super-secret"), "{debug}");
    assert!(!debug.contains("localuser"), "{debug}");

    let dev = parse_postgres_url(
        Environment::Develop,
        "postgresql://admin:pass@macro-db-dev.example.com:5432/macrodb?sslmode=verify-full",
    )
    .expect("valid dev db url");
    assert_eq!(dev.ssl_mode(), SslMode::VerifyFull);

    for (env, bad_url) in [
        (
            Environment::Local,
            "postgres://u:p@macro-db-dev.example.com:5432/macrodb",
        ),
        (
            Environment::Develop,
            "postgres://u:p@127.0.0.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://u:p@db.localhost:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:p@127.1:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:p@2130706433:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:p@0x7f000001:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Develop,
            "postgres://u:p@macro-db-prod.example.com:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:p@macro-db-dev.example.com:5432/macrodb?sslmode=require",
        ),
        (
            Environment::Production,
            "postgres://u:p@db.example.com:5432/macrodb?sslmode=disable",
        ),
        (
            Environment::Local,
            "postgres://u:p@127.0.0.1:5432/macrodb?host=evil.internal",
        ),
    ] {
        let err = parse_postgres_url(env, bad_url).expect_err("should refuse");
        assert!(!err.to_string().contains("evil.internal"), "{err}");
    }
}

#[test]
fn validates_dss_and_fusionauth_urls_strictly_per_environment() {
    assert_eq!(
        resolve_dss_url(Environment::Local, None, None, None)
            .expect("local default")
            .as_str(),
        "http://localhost:8086"
    );
    assert_eq!(
        resolve_dss_url(Environment::Develop, None, None, None)
            .expect("dev default")
            .as_str(),
        "https://dev-gateway.macro.com/dss"
    );
    assert_eq!(
        resolve_dss_url(Environment::Production, None, None, None)
            .expect("prod default")
            .as_str(),
        "https://gateway.macro.com/dss"
    );
    assert!(
        resolve_dss_url(
            Environment::Develop,
            Some("https://dev-gateway.macro.com/dss"),
            None,
            Some("https://gateway.macro.com/dss"),
        )
        .is_err()
    );
    assert!(
        resolve_dss_url(
            Environment::Develop,
            None,
            Some("https://dss-dev-a.example.com"),
            Some("https://dss-dev-b.example.com"),
        )
        .is_err()
    );

    for (env, bad_dss) in [
        (Environment::Local, "https://dev-gateway.macro.com/dss"),
        (Environment::Develop, "https://gateway.macro.com/dss"),
        (Environment::Develop, "http://dev-gateway.macro.com/dss"),
        (Environment::Develop, "https://foo.localhost:8086"),
        (Environment::Production, "https://dev-gateway.macro.com/dss"),
        (Environment::Production, "https://127.1/dss"),
    ] {
        assert!(
            validate_dss_url(env, bad_dss).is_err(),
            "env={env} dss={bad_dss}"
        );
    }

    assert_eq!(
        resolve_fusionauth_base_url(Environment::Local, None, None).expect("optional none"),
        None
    );
    assert_eq!(
        validate_fusionauth_base_url(Environment::Local, "http://127.0.0.1:9011/")
            .expect("local fusionauth")
            .as_str(),
        "http://127.0.0.1:9011"
    );
    assert_eq!(
        validate_fusionauth_base_url(Environment::Develop, "https://auth-dev.example.com/")
            .expect("dev fusionauth")
            .as_str(),
        "https://auth-dev.example.com"
    );

    for (env, bad_url) in [
        (Environment::Local, "https://auth-dev.example.com"),
        (Environment::Develop, "http://auth-dev.example.com"),
        (Environment::Develop, "https://127.0.0.1:9011"),
        (Environment::Develop, "https://auth.localhost:9011"),
        (Environment::Develop, "https://auth-prod.example.com"),
        (Environment::Production, "https://auth-dev.example.com"),
        (
            Environment::Production,
            "https://user:pass@auth.example.com",
        ),
        (Environment::Production, "https://auth.example.com?foo=bar"),
        (Environment::Production, "https://auth.example.com#frag"),
        (Environment::Local, "http://127.0.0.1:9011/../etc"),
    ] {
        assert!(
            validate_fusionauth_base_url(env, bad_url).is_err(),
            "env={env} url={bad_url}"
        );
    }

    assert!(
        validate_presigned_upload_url(
            Environment::Local,
            "http://127.0.0.1:4566/bucket/key?X-Amz-Signature=sig"
        )
        .is_ok()
    );
    assert!(
        validate_presigned_upload_url(
            Environment::Develop,
            "https://s3.us-east-1.example.com/bucket/key?X-Amz-Signature=sig"
        )
        .is_ok()
    );
    for (env, bad_presigned) in [
        (
            Environment::Local,
            "https://s3.us-east-1.example.com/bucket/key?sig=1",
        ),
        (
            Environment::Develop,
            "http://s3.us-east-1.example.com/bucket/key?sig=1",
        ),
        (
            Environment::Develop,
            "https://127.0.0.1:4566/bucket/key?sig=1",
        ),
        (
            Environment::Develop,
            "https://169.254.169.254/latest/meta-data",
        ),
        (
            Environment::Production,
            "https://[fe80::1]/bucket/key?sig=1",
        ),
        (
            Environment::Develop,
            "https://prod-bucket.s3.example.com/key?sig=1",
        ),
        (
            Environment::Production,
            "https://dev-bucket.s3.example.com/key?sig=1",
        ),
        (
            Environment::Production,
            "https://user:pass@s3.example.com/key?sig=1",
        ),
        (
            Environment::Production,
            "https://s3.example.com/key?sig=1#frag",
        ),
        (Environment::Local, "http://127.0.0.1:0/bucket/key?sig=1"),
    ] {
        assert!(
            validate_presigned_upload_url(env, bad_presigned).is_err(),
            "env={env} presigned={bad_presigned}"
        );
    }
}

#[test]
fn secret_newtypes_reject_invalid_values_and_redact_debug() {
    let internal = validate_internal_auth_key("secret-internal-key").expect("valid internal");
    let fa_key = validate_fusionauth_api_key("secret-fa-key").expect("valid fa");
    let gmail_secret = validate_gmail_client_secret("secret-gmail").expect("valid gmail secret");
    let idp_id = validate_fusionauth_identity_provider_id("secret-idp").expect("valid idp");
    let client_id = validate_gmail_client_id("secret-client-id").expect("valid client id");
    let token = GmailAccessToken::try_new("secret-access-token".to_owned()).expect("valid token");

    for (rendered, raw) in [
        (format!("{internal:?}"), "secret-internal-key"),
        (format!("{fa_key:?}"), "secret-fa-key"),
        (format!("{gmail_secret:?}"), "secret-gmail"),
        (format!("{idp_id:?}"), "secret-idp"),
        (format!("{client_id:?}"), "secret-client-id"),
        (format!("{token:?}"), "secret-access-token"),
    ] {
        assert!(rendered.contains("[REDACTED]"), "{rendered}");
        assert!(!rendered.contains(raw), "{rendered}");
    }

    for bad in ["", " leading", "trailing ", "has\0nul", "has\nnewline"] {
        assert!(validate_internal_auth_key(bad).is_err(), "bad={bad:?}");
        assert!(validate_fusionauth_api_key(bad).is_err(), "bad={bad:?}");
        assert!(validate_gmail_client_secret(bad).is_err(), "bad={bad:?}");
        assert!(
            validate_fusionauth_identity_provider_id(bad).is_err(),
            "bad={bad:?}"
        );
        assert!(validate_gmail_client_id(bad).is_err(), "bad={bad:?}");
        assert!(
            GmailAccessToken::try_new(bad.to_owned()).is_err(),
            "bad={bad:?}"
        );
    }
}

#[tokio::test]
async fn run_dry_run_counts_pending_attachments_without_writing() {
    let alice = sample_user("alice@example.com");
    let bob = sample_user("bob@example.com");
    let carol = sample_user("carol@example.com");

    let mut store = FakeStore::default();
    store.pending_by_user.insert(
        alice.clone(),
        vec![
            sample_attachment(Uuid::now_v7(), "1"),
            sample_attachment(Uuid::now_v7(), "2"),
        ],
    );
    store.pending_by_user.insert(bob.clone(), Vec::new());
    store
        .fail_fetch_users
        .insert(carol.clone(), "no email link found for user");

    let request = BackfillRequest {
        environment: Environment::Local,
        mode: BackfillMode::DryRun,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        dss_url: "http://localhost:8086".to_owned(),
        fusionauth_base_url: None,
        upload_concurrency: UploadConcurrency::DEFAULT,
    };

    let report = run_dry_run(&store, request, vec![alice, bob, carol]).await;
    assert_eq!(report.outcome(), Outcome::PartialFailure);
    assert_eq!(report.total_users, 3);
    assert_eq!(report.succeeded_users, 2);
    assert_eq!(report.users_without_attachments, 1);
    assert_eq!(report.failed_users, 1);
    assert_eq!(report.total_pending_attachments, 2);
    assert_eq!(report.total_uploaded_attachments, 0);
    assert_eq!(*store.exists_calls.lock().expect("lock exists_calls"), 0);
    assert_eq!(report.results[0].status, UserStatus::Planned);
    assert_eq!(report.results[1].status, UserStatus::NoAttachments);
    assert_eq!(report.results[2].status, UserStatus::Failed);
}

#[tokio::test]
async fn run_execute_skips_existing_gmail_400_404_500_unsupported_and_continues_on_failures() {
    let empty_user = sample_user("empty@example.com");
    let ok_user = sample_user("ok@example.com");
    let partial_user = sample_user("partial@example.com");
    let token_fail_user = sample_user("tokenfail@example.com");

    let existing_att = Uuid::now_v7();
    let ok_att = Uuid::now_v7();
    let skip_404_att = Uuid::now_v7();
    let skip_ext_att = Uuid::now_v7();
    let fail_exists_att = Uuid::now_v7();
    let fail_gmail_att = Uuid::now_v7();
    let fail_dss_att = Uuid::now_v7();
    let token_fail_att = Uuid::now_v7();

    let mut store = FakeStore::default();
    store.existing_in_dss.insert(existing_att);
    store
        .fail_exists_attachments
        .insert(fail_exists_att, "checking existing DSS document failed");
    store.pending_by_user.insert(empty_user.clone(), Vec::new());
    store.pending_by_user.insert(
        ok_user.clone(),
        vec![
            sample_attachment(existing_att, "existing"),
            sample_attachment(ok_att, "ok"),
            sample_attachment(skip_404_att, "404"),
            sample_attachment(skip_ext_att, "ext"),
        ],
    );
    store.pending_by_user.insert(
        partial_user.clone(),
        vec![
            sample_attachment(fail_exists_att, "dbcheck"),
            sample_attachment(fail_gmail_att, "401"),
            sample_attachment(fail_dss_att, "dss"),
        ],
    );
    store.pending_by_user.insert(
        token_fail_user.clone(),
        vec![sample_attachment(token_fail_att, "tf")],
    );

    let mut gmail = FakeGmail::default();
    gmail
        .fail_token_users
        .insert(token_fail_user.clone(), "FusionAuth lookup failed");
    gmail.download_results.insert(skip_404_att, Err(404));
    gmail
        .fail_downloads
        .insert(fail_gmail_att, "Gmail API authentication failed (HTTP 401)");

    let mut dss = FakeDss::default();
    dss.skip_attachments
        .insert(skip_ext_att, "unsupported file extension or mime type");
    dss.fail_attachments
        .insert(fail_dss_att, "DSS create_document failed with HTTP 500");

    let request = BackfillRequest {
        environment: Environment::Local,
        mode: BackfillMode::Execute,
        database: "127.0.0.1:5432/macrodb".to_owned(),
        dss_url: "http://127.0.0.1:8086".to_owned(),
        fusionauth_base_url: Some("http://127.0.0.1:9011".to_owned()),
        upload_concurrency: parse_upload_concurrency("4").expect("four"),
    };

    let report = run_execute(
        &store,
        &gmail,
        &dss,
        request,
        vec![empty_user, ok_user, partial_user, token_fail_user],
    )
    .await;

    // empty_user must NOT trigger a FusionAuth/OAuth token acquisition call.
    assert_eq!(*gmail.token_calls.lock().expect("lock"), 3);
    // existing_att must NOT be downloaded from Gmail.
    assert!(
        !gmail
            .downloaded_ids
            .lock()
            .expect("lock downloaded_ids")
            .contains(&existing_att)
    );
    assert_eq!(report.outcome(), Outcome::PartialFailure);
    assert_eq!(report.total_users, 4);
    assert_eq!(report.succeeded_users, 2);
    assert_eq!(report.users_without_attachments, 1);
    assert_eq!(report.failed_users, 2);
    assert_eq!(report.total_pending_attachments, 8);
    assert_eq!(report.total_uploaded_attachments, 1);
    assert_eq!(report.total_skipped_attachments, 3);
    assert_eq!(report.total_failed_attachments, 3);

    assert_eq!(report.results[0].status, UserStatus::NoAttachments);
    assert_eq!(report.results[1].status, UserStatus::Ok);
    assert_eq!(report.results[1].uploaded_attachments, 1);
    assert_eq!(report.results[1].skipped_attachments, 3);
    assert_eq!(report.results[2].status, UserStatus::PartialFailure);
    assert_eq!(report.results[2].failed_attachments, 3);
    assert_eq!(report.results[3].status, UserStatus::Failed);

    assert_eq!(*dss.uploaded.lock().expect("lock uploaded"), vec![ok_att]);
}
