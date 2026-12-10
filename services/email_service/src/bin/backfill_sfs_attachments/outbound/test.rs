use std::io;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use email_api_client_core::models::EmailApiError;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use tracing_subscriber::EnvFilter;
use url::Url;
use uuid::Uuid;

use crate::core::{
    BackfillMode, GmailDownloadError, parse_postgres_url, validate_fusionauth_api_key,
    validate_fusionauth_base_url, validate_fusionauth_identity_provider_id,
    validate_gmail_client_id, validate_gmail_client_secret, validate_internal_auth_key,
    validate_sfs_url,
};

use super::*;

#[derive(Clone, Default)]
struct SharedBuffer(Arc<Mutex<Vec<u8>>>);

struct BufferWriter(Arc<Mutex<Vec<u8>>>);

impl io::Write for BufferWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("lock buffer").extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for SharedBuffer {
    type Writer = BufferWriter;

    fn make_writer(&'a self) -> Self::Writer {
        BufferWriter(Arc::clone(&self.0))
    }
}

#[test]
fn raw_env_config_debug_redacts_all_secrets_and_macro_ids() {
    let raw = RawEnvConfig {
        database_url: Some("postgres://admin:secret-db-pass@127.0.0.1:5432/macrodb".to_owned()),
        macro_ids: Some("macro|alice-secret@example.com".to_owned()),
        internal_auth_key: Some("secret-internal-key".to_owned()),
        fusionauth_api_key: Some("secret-fusionauth-key".to_owned()),
        fusionauth_identity_provider_id: Some("secret-idp-id".to_owned()),
        gmail_client_id: Some("secret-gmail-client-id".to_owned()),
        gmail_client_secret: Some("secret-gmail-client-secret".to_owned()),
        ..Default::default()
    };

    let debug = format!("{raw:?}");
    for secret in [
        "secret-db-pass",
        "alice-secret@example.com",
        "secret-internal-key",
        "secret-fusionauth-key",
        "secret-idp-id",
        "secret-gmail-client-id",
        "secret-gmail-client-secret",
    ] {
        assert!(!debug.contains(secret), "{debug}");
    }
}

#[test]
fn build_postgres_options_sets_read_only_on_dry_run_only() {
    let target = parse_postgres_url(
        Environment::Local,
        "postgres://localuser:secret@127.0.0.1:5439/macrodb?sslmode=disable",
    )
    .expect("valid local target");

    let dry_run_opts = build_postgres_options(&target, BackfillMode::DryRun);
    assert_eq!(dry_run_opts.get_host(), "127.0.0.1");
    assert_eq!(dry_run_opts.get_port(), 5439);
    assert_eq!(dry_run_opts.get_database(), Some("macrodb"));
    assert_eq!(dry_run_opts.get_username(), "localuser");
    let dry_run_debug = format!("{dry_run_opts:?}");
    assert!(
        dry_run_debug.contains("default_transaction_read_only"),
        "{dry_run_debug}"
    );

    let execute_opts = build_postgres_options(&target, BackfillMode::Execute);
    let execute_debug = format!("{execute_opts:?}");
    assert!(
        !execute_debug.contains("default_transaction_read_only"),
        "{execute_debug}"
    );
}

#[test]
fn sanitize_sqlx_and_classify_gmail_errors_never_leak_raw_details() {
    let secret = "macro|alice@example.com-and-pg-password";
    let sqlx_err = sanitize_sqlx_error(
        "fetching pending attachments",
        &sqlx::Error::Protocol(secret.to_owned()),
    );
    let rendered = sqlx_err.format_current_context().to_string();
    assert!(
        rendered.contains("fetching pending attachments"),
        "{rendered}"
    );
    assert!(!rendered.contains(secret), "{rendered}");

    assert!(matches!(
        classify_gmail_error(EmailApiError::NotFound),
        GmailDownloadError::Skipped { status_code: 404 }
    ));
    assert!(matches!(
        classify_gmail_error(EmailApiError::Permanent {
            message: "Gmail API returned 400 Bad Request: private body".to_owned()
        }),
        GmailDownloadError::Skipped { status_code: 400 }
    ));
    assert!(matches!(
        classify_gmail_error(EmailApiError::Transient {
            message: "Gmail API returned 500 Internal Server Error: private body".to_owned()
        }),
        GmailDownloadError::Skipped { status_code: 500 }
    ));

    match classify_gmail_error(EmailApiError::Permanent {
        message: format!("Gmail API returned 422: {secret}"),
    }) {
        GmailDownloadError::Failed(err) => {
            let msg = err.format_current_context().to_string();
            assert!(!msg.contains(secret), "{msg}");
        }
        GmailDownloadError::Skipped { .. } => panic!("expected Failed for 422"),
    }
}

#[test]
fn subscriber_filters_targets_strictly_even_under_trace() {
    let buffer = SharedBuffer::default();
    let sub = subscriber(EnvFilter::new("trace"), buffer.clone());

    tracing::subscriber::with_default(sub, || {
        tracing::info!(
            target: "backfill_sfs_attachments::core",
            "attachment backfill starting"
        );
        tracing::trace!(
            target: "sqlx::query",
            "postgres://user:secret@db.example.com/macrodb macro|alice@example.com"
        );
        tracing::trace!(
            target: "reqwest::connect",
            "Authorization: secret-fusionauth-key"
        );
        tracing::trace!(target: "hyper_util::client", "secret-oauth-token");
    });

    let output = String::from_utf8(buffer.0.lock().expect("lock buffer").clone()).expect("utf-8");
    assert!(output.contains("attachment backfill starting"), "{output}");
    assert!(!output.contains("secret"), "{output}");
    assert!(!output.contains("sqlx"), "{output}");
    assert!(!output.contains("reqwest"), "{output}");
    assert!(!output.contains("hyper"), "{output}");
    assert!(!output.contains("alice@example.com"), "{output}");
}

#[tokio::test]
async fn fusionauth_and_google_oauth_flow_succeeds_and_sanitizes_errors_against_wiremock() {
    let fusionauth_server = wiremock::MockServer::start().await;
    let google_server = wiremock::MockServer::start().await;

    let fa_api_key = "fa-api-secret-key-999";
    let fa_idp_id = "idp-google-123";
    let client_id = "gmail-client-id-456";
    let client_secret = "gmail-client-secret-789";
    let refresh_token = "oauth-refresh-token-secret";
    let access_token = "oauth-access-token-secret";

    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/api/user"))
        .and(wiremock::matchers::query_param(
            "email",
            "alice+tag@example.com",
        ))
        .and(wiremock::matchers::header("authorization", fa_api_key))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "user": { "id": "fa-user-42" }
            })),
        )
        .mount(&fusionauth_server)
        .await;

    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/api/identity-provider/link"))
        .and(wiremock::matchers::query_param(
            "identityProviderId",
            fa_idp_id,
        ))
        .and(wiremock::matchers::query_param("userId", "fa-user-42"))
        .and(wiremock::matchers::header("authorization", fa_api_key))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "identityProviderLinks": [{ "token": refresh_token }]
            })),
        )
        .mount(&fusionauth_server)
        .await;

    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/token"))
        .and(wiremock::matchers::body_json(serde_json::json!({
            "client_id": client_id,
            "client_secret": client_secret,
            "refresh_token": refresh_token,
            "grant_type": "refresh_token"
        })))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "access_token": access_token
            })),
        )
        .mount(&google_server)
        .await;

    let auth = GmailAuthConfig {
        fusionauth_base_url: validate_fusionauth_base_url(
            Environment::Local,
            &fusionauth_server.uri(),
        )
        .expect("loopback fusionauth uri"),
        fusionauth_api_key: validate_fusionauth_api_key(fa_api_key).expect("fa key"),
        fusionauth_identity_provider_id: validate_fusionauth_identity_provider_id(fa_idp_id)
            .expect("idp"),
        gmail_client_id: validate_gmail_client_id(client_id).expect("client id"),
        gmail_client_secret: validate_gmail_client_secret(client_secret).expect("client secret"),
    };
    let google_token_url = Url::parse(&format!("{}/token", google_server.uri())).expect("url");
    let source =
        HttpGmailAttachmentSource::with_token_url(auth, google_token_url).expect("build source");

    let alice = MacroUserIdStr::try_from("macro|alice+tag@example.com".to_owned()).expect("id");
    let acquired = source
        .acquire_access_token(&alice)
        .await
        .expect("acquire token");
    assert_eq!(acquired.expose(), access_token);

    // Redirect on FusionAuth must be refused (302 is non-success when Policy::none() is set)
    // and never echo secrets or email addresses.
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path("/api/user"))
        .and(wiremock::matchers::query_param(
            "email",
            "redirect@example.com",
        ))
        .respond_with(
            wiremock::ResponseTemplate::new(302)
                .insert_header("location", "https://evil.example.com/steal")
                .set_body_string(format!("{fa_api_key} redirect@example.com")),
        )
        .mount(&fusionauth_server)
        .await;

    let redirect_user =
        MacroUserIdStr::try_from("macro|redirect@example.com".to_owned()).expect("id");
    let err = source
        .acquire_access_token(&redirect_user)
        .await
        .expect_err("refuse redirect");
    let err_text = err.format_current_context().to_string();
    assert!(err_text.contains("302"), "{err_text}");
    assert!(!err_text.contains(fa_api_key), "{err_text}");
    assert!(!err_text.contains("redirect@example.com"), "{err_text}");
    assert!(!err_text.contains("evil.example.com"), "{err_text}");
}

#[tokio::test]
async fn http_sfs_uploader_uploads_without_redirects_against_wiremock() {
    let server = wiremock::MockServer::start().await;
    let file_id = Uuid::now_v7();
    let upload_url = format!("{}/upload-blob", server.uri());

    wiremock::Mock::given(wiremock::matchers::method("PUT"))
        .and(wiremock::matchers::path("/internal/file"))
        .and(wiremock::matchers::header(
            "x-internal-auth-key",
            "test-sfs-key",
        ))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "upload_url": upload_url,
                "file_location": format!("{}/file/{}", server.uri(), file_id.hyphenated()),
                "id": file_id.hyphenated().to_string()
            })),
        )
        .mount(&server)
        .await;

    wiremock::Mock::given(wiremock::matchers::method("PUT"))
        .and(wiremock::matchers::path("/upload-blob"))
        .and(wiremock::matchers::header("content-type", "image/png"))
        .respond_with(wiremock::ResponseTemplate::new(200))
        .mount(&server)
        .await;

    let sfs_url = validate_sfs_url(Environment::Local, &server.uri()).expect("loopback sfs uri");
    let auth_key = validate_internal_auth_key("test-sfs-key").expect("valid key");
    let uploader = HttpSfsAttachmentUploader::new(&sfs_url, &auth_key).expect("build uploader");

    let uploaded_id = uploader
        .upload_attachment(Bytes::from_static(b"png-bytes"), "image/png")
        .await
        .expect("upload attachment");
    assert_eq!(uploaded_id, file_id);
}
