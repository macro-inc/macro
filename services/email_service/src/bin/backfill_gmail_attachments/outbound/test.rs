use std::io;
use std::sync::{Arc, Mutex};

use bytes::Bytes;
use chrono::Utc;
use macro_env::Environment;
use macro_user_id::user_id::MacroUserIdStr;
use reqwest::StatusCode;
use tracing_subscriber::EnvFilter;
use url::Url;
use uuid::Uuid;

use crate::core::{
    BackfillMode, DssUploadError, GmailDownloadError, PendingAttachment, parse_postgres_url,
    validate_dss_url, validate_fusionauth_api_key, validate_fusionauth_base_url,
    validate_fusionauth_identity_provider_id, validate_gmail_client_id,
    validate_gmail_client_secret, validate_internal_auth_key,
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

fn sample_attachment(filename: Option<&str>, mime_type: &str) -> PendingAttachment {
    PendingAttachment {
        link_id: Uuid::now_v7(),
        attachment_db_id: Uuid::now_v7(),
        email_provider_id: "msg-1".to_owned(),
        provider_attachment_id: "att-1".to_owned(),
        mime_type: mime_type.to_owned(),
        filename: filename.map(ToOwned::to_owned),
        internal_date_ts: Utc::now(),
    }
}

fn dss_create_response_json(presigned_url: Option<&str>, content_type: &str) -> serde_json::Value {
    let mut doc = serde_json::json!({
        "documentMetadata": {
            "documentId": "doc-123",
            "documentVersionId": 1,
            "owner": "macro|alice@example.com",
            "documentName": "report",
            "fileType": "pdf",
            "createdAt": "2026-01-01T00:00:00Z",
            "updatedAt": "2026-01-01T00:00:00Z"
        },
        "contentType": content_type,
        "fileType": "pdf"
    });
    if let Some(url) = presigned_url {
        doc["presignedUrl"] = serde_json::Value::String(url.to_owned());
    }
    serde_json::json!({ "error": false, "data": doc })
}

#[test]
fn raw_env_config_debug_redacts_all_secrets_and_macro_ids() {
    let raw = RawEnvConfig {
        database_url: Some("postgres://admin:secret-db-pass@127.0.0.1:5432/macrodb".to_owned()),
        macro_ids: Some("macro|alice-secret@example.com".to_owned()),
        dss_url: Some("https://user:secret-dss-url-pass@dss.example.com".to_owned()),
        override_dss_url: Some("https://user:secret-override-pass@dss.example.com".to_owned()),
        fusionauth_base_url: Some("https://user:secret-fa-url-pass@auth.example.com".to_owned()),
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
        "secret-dss-url-pass",
        "secret-override-pass",
        "secret-fa-url-pass",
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
        classify_gmail_status(StatusCode::NOT_FOUND),
        GmailDownloadError::Skipped { status_code: 404 }
    ));
    assert!(matches!(
        classify_gmail_status(StatusCode::BAD_REQUEST),
        GmailDownloadError::Skipped { status_code: 400 }
    ));
    assert!(matches!(
        classify_gmail_status(StatusCode::INTERNAL_SERVER_ERROR),
        GmailDownloadError::Skipped { status_code: 500 }
    ));

    match classify_gmail_status(StatusCode::UNPROCESSABLE_ENTITY) {
        GmailDownloadError::Failed(err) => {
            let msg = err.format_current_context().to_string();
            assert!(msg.contains("422"), "{msg}");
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
            target: "backfill_gmail_attachments::core",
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
    let gmail_server = wiremock::MockServer::start().await;
    let gmail_api_url = Url::parse(&format!("{}/gmail/v1", gmail_server.uri())).expect("url");
    let source = HttpGmailAttachmentSource::with_endpoints(auth, google_token_url, gmail_api_url)
        .expect("build source");

    let alice = MacroUserIdStr::try_from("macro|alice+tag@example.com".to_owned()).expect("id");
    let acquired = source
        .acquire_access_token(&alice)
        .await
        .expect("acquire token");
    assert_eq!(acquired.expose(), access_token);

    // Download attachment via hardened Gmail client (200 base64url, 404 skip, 302 redirect refusal).
    let expected_bytes = b"hello-gmail-pdf";
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path(
            "/gmail/v1/users/me/messages/msg-1/attachments/att-1",
        ))
        .and(wiremock::matchers::header(
            "authorization",
            format!("Bearer {access_token}"),
        ))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "size": expected_bytes.len(),
                "data": URL_SAFE_NO_PAD.encode(expected_bytes)
            })),
        )
        .mount(&gmail_server)
        .await;
    let att_ok = sample_attachment(Some("hello.pdf"), "application/pdf");
    let downloaded = source
        .download_attachment(&acquired, &att_ok)
        .await
        .expect("download attachment");
    assert_eq!(downloaded.as_ref(), expected_bytes);

    let mut att_404 = sample_attachment(Some("gone.pdf"), "application/pdf");
    att_404.provider_attachment_id = "att-404".to_owned();
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path(
            "/gmail/v1/users/me/messages/msg-1/attachments/att-404",
        ))
        .respond_with(wiremock::ResponseTemplate::new(404))
        .mount(&gmail_server)
        .await;
    assert!(matches!(
        source.download_attachment(&acquired, &att_404).await,
        Err(GmailDownloadError::Skipped { status_code: 404 })
    ));

    let mut att_redirect = sample_attachment(Some("redir.pdf"), "application/pdf");
    att_redirect.provider_attachment_id = "att-302".to_owned();
    wiremock::Mock::given(wiremock::matchers::method("GET"))
        .and(wiremock::matchers::path(
            "/gmail/v1/users/me/messages/msg-1/attachments/att-302",
        ))
        .respond_with(
            wiremock::ResponseTemplate::new(302)
                .insert_header("location", "https://evil.example.com/steal")
                .set_body_string(access_token),
        )
        .mount(&gmail_server)
        .await;
    match source.download_attachment(&acquired, &att_redirect).await {
        Err(GmailDownloadError::Failed(err)) => {
            let msg = err.format_current_context().to_string();
            assert!(msg.contains("302"), "{msg}");
            assert!(!msg.contains(access_token), "{msg}");
            assert!(!msg.contains("evil.example.com"), "{msg}");
        }
        other => panic!("expected Failed for Gmail 302, got {other:?}"),
    }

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
async fn http_dss_uploader_uploads_without_redirects_and_isolates_auth_headers_against_wiremock() {
    let dss_server = wiremock::MockServer::start().await;
    let storage_server = wiremock::MockServer::start().await;

    let payload = Bytes::from_static(b"%PDF-1.7 sample attachment bytes");
    let (expected_hex, expected_b64) = calculate_hashes(&payload);
    let presigned_url = format!(
        "{}/presigned-put?X-Amz-Signature=super-secret-sig-123",
        storage_server.uri()
    );
    let alice = MacroUserIdStr::try_from("macro|alice@example.com".to_owned()).expect("id");
    let attachment = sample_attachment(Some("report.pdf"), "application/pdf");

    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/internal/documents"))
        .and(wiremock::matchers::header(
            DSS_AUTH_HEADER_KEY,
            "test-dss-internal-key",
        ))
        .and(wiremock::matchers::header(
            DSS_USER_ID_HEADER_KEY,
            alice.as_ref(),
        ))
        .and(wiremock::matchers::body_partial_json(serde_json::json!({
            "sha": expected_hex,
            "documentName": "report",
            "fileType": "pdf",
            "mimeType": "application/pdf",
            "emailAttachmentId": attachment.attachment_db_id,
            "isTask": false,
            "skipHistory": true
        })))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_json(dss_create_response_json(
                Some(&presigned_url),
                "application/pdf",
            )),
        )
        .mount(&dss_server)
        .await;

    wiremock::Mock::given(wiremock::matchers::method("PUT"))
        .and(wiremock::matchers::path("/presigned-put"))
        .and(wiremock::matchers::header(
            "content-type",
            "application/pdf",
        ))
        .and(wiremock::matchers::header(
            AMZ_CHECKSUM_SHA256_HEADER,
            expected_b64.as_str(),
        ))
        .respond_with(wiremock::ResponseTemplate::new(200))
        .mount(&storage_server)
        .await;

    let dss_url = validate_dss_url(Environment::Local, &dss_server.uri()).expect("loopback dss");
    let auth_key = validate_internal_auth_key("test-dss-internal-key").expect("valid key");
    let uploader =
        HttpDssAttachmentUploader::new(Environment::Local, dss_url, auth_key).expect("uploader");

    uploader
        .upload_attachment(&alice, &attachment, payload.clone())
        .await
        .expect("upload succeeds");

    // Verify internal auth header was NEVER sent to the presigned storage server.
    let storage_requests = storage_server.received_requests().await.expect("requests");
    assert_eq!(storage_requests.len(), 1);
    assert!(
        !storage_requests[0]
            .headers
            .contains_key(DSS_AUTH_HEADER_KEY)
    );
    assert!(
        !storage_requests[0]
            .headers
            .contains_key(DSS_USER_ID_HEADER_KEY)
    );
}

#[tokio::test]
async fn http_dss_uploader_handles_dedup_skip_redirects_and_sanitized_s3_errors() {
    let dss_server = wiremock::MockServer::start().await;
    let storage_server = wiremock::MockServer::start().await;
    let alice = MacroUserIdStr::try_from("macro|alice@example.com".to_owned()).expect("id");

    let dss_url = validate_dss_url(Environment::Local, &dss_server.uri()).expect("loopback dss");
    let auth_key = validate_internal_auth_key("secret-dss-key-777").expect("valid key");
    let uploader =
        HttpDssAttachmentUploader::new(Environment::Local, dss_url, auth_key).expect("uploader");

    // 1. Unsupported extension is skipped before touching DSS.
    let weird = sample_attachment(Some("noextension"), "application/x-unknown-weird-type");
    let skip_ext = uploader
        .upload_attachment(&alice, &weird, Bytes::from_static(b"data"))
        .await
        .expect_err("skip unsupported extension");
    assert!(matches!(skip_ext, DssUploadError::Skipped { .. }));
    assert!(
        dss_server
            .received_requests()
            .await
            .expect("requests")
            .is_empty()
    );

    // 2. DSS returning presignedUrl: None succeeds without calling storage.
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/internal/documents"))
        .respond_with(
            wiremock::ResponseTemplate::new(200)
                .set_body_json(dss_create_response_json(None, "application/pdf")),
        )
        .up_to_n_times(1)
        .mount(&dss_server)
        .await;
    let pdf = sample_attachment(Some("dedup.pdf"), "application/pdf");
    uploader
        .upload_attachment(&alice, &pdf, Bytes::from_static(b"dedup-bytes"))
        .await
        .expect("dedup succeeds without PUT");

    // 3. DSS 404 with EMAIL_ATTACHMENT_NOT_FOUND returns Skipped.
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/internal/documents"))
        .respond_with(
            wiremock::ResponseTemplate::new(404)
                .set_body_json(serde_json::json!({ "code": EMAIL_ATTACHMENT_NOT_FOUND_CODE })),
        )
        .up_to_n_times(1)
        .mount(&dss_server)
        .await;
    let deleted = uploader
        .upload_attachment(&alice, &pdf, Bytes::from_static(b"bytes"))
        .await
        .expect_err("skip deleted attachment");
    assert!(matches!(deleted, DssUploadError::Skipped { .. }));

    // 4. DSS 302 redirect is refused without leaking secret body.
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/internal/documents"))
        .respond_with(
            wiremock::ResponseTemplate::new(302)
                .insert_header("location", "https://evil.example.com/dss")
                .set_body_string("secret-dss-key-777 alice@example.com"),
        )
        .up_to_n_times(1)
        .mount(&dss_server)
        .await;
    let redirect_err = uploader
        .upload_attachment(&alice, &pdf, Bytes::from_static(b"bytes"))
        .await
        .expect_err("refuse dss redirect");
    match redirect_err {
        DssUploadError::Failed(err) => {
            let msg = err.format_current_context().to_string();
            assert!(msg.contains("302"), "{msg}");
            assert!(!msg.contains("secret-dss-key-777"), "{msg}");
            assert!(!msg.contains("alice@example.com"), "{msg}");
        }
        DssUploadError::Skipped { .. } => panic!("expected Failed for 302"),
    }

    // 5. Presigned PUT S3 error extracts only <Code> and never echoes presigned credentials or body.
    let secret_presigned = format!(
        "{}/s3-error?X-Amz-Security-Token=aws-secret-session-token-999",
        storage_server.uri()
    );
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/internal/documents"))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_json(dss_create_response_json(
                Some(&secret_presigned),
                "application/pdf",
            )),
        )
        .up_to_n_times(1)
        .mount(&dss_server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("PUT"))
        .and(wiremock::matchers::path("/s3-error"))
        .respond_with(wiremock::ResponseTemplate::new(403).set_body_string(
            "<Error><Code>AccessDenied</Code><Message>secret-s3-detail</Message></Error>",
        ))
        .up_to_n_times(1)
        .mount(&storage_server)
        .await;
    let s3_err = uploader
        .upload_attachment(&alice, &pdf, Bytes::from_static(b"bytes"))
        .await
        .expect_err("s3 403 fails");
    match s3_err {
        DssUploadError::Failed(err) => {
            let msg = err.format_current_context().to_string();
            assert!(msg.contains("403"), "{msg}");
            assert!(msg.contains("AccessDenied"), "{msg}");
            assert!(!msg.contains("aws-secret-session-token-999"), "{msg}");
            assert!(!msg.contains("secret-s3-detail"), "{msg}");
        }
        DssUploadError::Skipped { .. } => panic!("expected Failed for 403"),
    }

    // 6. Presigned PUT 302 redirect is refused without following or echoing presigned credentials.
    let redirect_presigned = format!(
        "{}/s3-redirect?X-Amz-Credential=aws-secret-cred-888",
        storage_server.uri()
    );
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/internal/documents"))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_json(dss_create_response_json(
                Some(&redirect_presigned),
                "application/pdf",
            )),
        )
        .up_to_n_times(1)
        .mount(&dss_server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("PUT"))
        .and(wiremock::matchers::path("/s3-redirect"))
        .respond_with(
            wiremock::ResponseTemplate::new(302)
                .insert_header("location", "https://evil.example.com/exfil")
                .set_body_string("aws-secret-cred-888"),
        )
        .up_to_n_times(1)
        .mount(&storage_server)
        .await;
    let put_redirect_err = uploader
        .upload_attachment(&alice, &pdf, Bytes::from_static(b"bytes"))
        .await
        .expect_err("refuse presigned put redirect");
    match put_redirect_err {
        DssUploadError::Failed(err) => {
            let msg = err.format_current_context().to_string();
            assert!(msg.contains("302"), "{msg}");
            assert!(!msg.contains("aws-secret-cred-888"), "{msg}");
            assert!(!msg.contains("evil.example.com"), "{msg}");
        }
        DssUploadError::Skipped { .. } => panic!("expected Failed for presigned 302"),
    }

    // 7. Empty (0-byte) attachment sends explicit Content-Length: 0 to avoid S3/R2 HTTP 411.
    let empty_presigned = format!(
        "{}/empty-put?X-Amz-Signature=empty-sig",
        storage_server.uri()
    );
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/internal/documents"))
        .respond_with(
            wiremock::ResponseTemplate::new(200).set_body_json(dss_create_response_json(
                Some(&empty_presigned),
                "application/pdf",
            )),
        )
        .up_to_n_times(1)
        .mount(&dss_server)
        .await;
    wiremock::Mock::given(wiremock::matchers::method("PUT"))
        .and(wiremock::matchers::path("/empty-put"))
        .and(wiremock::matchers::header("content-length", "0"))
        .respond_with(wiremock::ResponseTemplate::new(200))
        .up_to_n_times(1)
        .mount(&storage_server)
        .await;
    uploader
        .upload_attachment(&alice, &pdf, Bytes::new())
        .await
        .expect("0-byte upload sends content-length: 0");

    // 8. Missing filename is skipped without calling DSS, and non-matching DSS 404 fails.
    let missing_name = sample_attachment(None, "application/pdf");
    assert!(matches!(
        uploader
            .upload_attachment(&alice, &missing_name, Bytes::from_static(b"x"))
            .await,
        Err(DssUploadError::Skipped { .. })
    ));

    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::path("/internal/documents"))
        .respond_with(
            wiremock::ResponseTemplate::new(404)
                .set_body_json(serde_json::json!({ "code": "OTHER_NOT_FOUND" })),
        )
        .up_to_n_times(1)
        .mount(&dss_server)
        .await;
    assert!(matches!(
        uploader
            .upload_attachment(&alice, &pdf, Bytes::from_static(b"bytes"))
            .await,
        Err(DssUploadError::Failed(_))
    ));
}
