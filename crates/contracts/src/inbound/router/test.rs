//! The signing routes over HTTP: the secret travels in a header, refusals
//! are JSON a client can branch on, and nothing is cacheable.

use std::sync::Arc;

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{Request, StatusCode};
use rate_limit::domain::models::RateLimitOk;
use rate_limit::{RateLimitConfig, RateLimitKey, RateLimitResult, RateLimitService};
use rootcause::Report;
use tower::ServiceExt;

use super::error::{ApiError, ErrorCode, ErrorResponse};
use super::{SIGNING_LINK_HEADER, signing_router};
use crate::domain::lifecycle::fixtures::{MSA, ORDER_FORM};
use crate::domain::lifecycle::fixtures::{SARAH, SENT_AT, acme_fields, acme_input, at};
use crate::domain::models::DocumentSource;
use crate::domain::ports::DocumentUpload;
use crate::domain::service::NewPacket;
use crate::domain::service::test::fakes::Shared;
use crate::domain::views::{SessionMode, SigningSession};

const AVERY_USER: &str = "macro|avery.lee@macro.example";
const SARAH_EMAIL: &str = "sarah.chen@acme.example";
const MAX_BODY: usize = 1024 * 1024;

/// A limiter that lets everything through.
#[derive(Clone)]
struct Unlimited;

impl RateLimitService for Unlimited {
    async fn check_rate_limit(
        &self,
        key: RateLimitKey,
        config: RateLimitConfig,
    ) -> Result<RateLimitResult, Report> {
        Ok(Ok(RateLimitOk::new_testing_value(1, key, config)))
    }

    async fn rollback_ticket(&self, _ticket: RateLimitOk) -> Result<(), Report> {
        Ok(())
    }
}

/// The signing routes over a sent Acme packet, and Sarah's mailed link.
async fn app() -> (Router, String) {
    let shared = Shared::at(at(SENT_AT));
    let service = Arc::new(shared.service());
    let workspace = service.workspace(AVERY_USER).await.unwrap();
    let mut documents = Vec::new();
    for (name, page_count) in [("Order Form", 2), ("Master Services Agreement", 14)] {
        let upload = DocumentUpload {
            name: name.to_owned(),
            bytes: format!("%PDF-1.7\n{name}").into(),
            page_count,
            source: DocumentSource::Upload,
            converted_from: None,
        };
        documents.push(service.import_document(AVERY_USER, upload).await.unwrap());
    }
    let input = acme_input();
    let draft = service
        .create_draft(
            AVERY_USER,
            NewPacket {
                title: input.title,
                documents: documents.iter().map(|document| document.id).collect(),
                recipients: input.recipients,
                signing_order: input.signing_order,
                database_ids: vec![workspace.databases[0].id],
                company: None,
                expiration_days: None,
                reminder_days: None,
            },
        )
        .await
        .unwrap();
    let fields = acme_fields()
        .into_iter()
        .map(|mut field| {
            field.document_id = if field.document_id == ORDER_FORM {
                documents[0].id
            } else {
                assert_eq!(field.document_id, MSA);
                documents[1].id
            };
            field
        })
        .collect();
    service
        .save_fields(AVERY_USER, draft.id, fields)
        .await
        .unwrap();
    service.send(AVERY_USER, draft.id).await.unwrap();
    service.deliver_mail(10).await.unwrap();

    let link = shared.links_sent_to(SARAH_EMAIL).remove(0);
    (signing_router(service, Unlimited), link)
}

fn get(path: &str, link: Option<&str>) -> Request<Body> {
    let mut request = Request::get(path);
    if let Some(link) = link {
        request = request.header(SIGNING_LINK_HEADER, link);
    }
    request.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn a_link_in_the_header_opens_its_session() {
    let (app, link) = app().await;

    let response = app.oneshot(get("/session", Some(&link))).await.unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[CACHE_CONTROL], "no-store");
    let body = to_bytes(response.into_body(), MAX_BODY).await.unwrap();
    let session: SigningSession = serde_json::from_slice(&body).unwrap();
    assert_eq!(session.mode, SessionMode::Sign);
    assert_eq!(session.recipient_id, SARAH);
    // The wire names are the web app's.
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(json["recipientId"].is_string());
    assert!(json["packet"]["signingOrder"].is_string());
}

#[tokio::test]
async fn a_request_without_a_working_link_is_refused_as_json() {
    let (app, _) = app().await;

    for link in [None, Some("not-a-link"), Some(&*"0".repeat(64))] {
        let response = app.clone().oneshot(get("/session", link)).await.unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert_eq!(response.headers()[CACHE_CONTROL], "no-store");
        let body = to_bytes(response.into_body(), MAX_BODY).await.unwrap();
        let refusal: ErrorResponse = serde_json::from_slice(&body).unwrap();
        assert_eq!(refusal.code, ErrorCode::LinkUnavailable);
    }
}

#[tokio::test]
async fn a_document_is_served_as_a_pdf_to_its_signer() {
    let (app, link) = app().await;
    let session = app
        .clone()
        .oneshot(get("/session", Some(&link)))
        .await
        .unwrap();
    let body = to_bytes(session.into_body(), MAX_BODY).await.unwrap();
    let session: SigningSession = serde_json::from_slice(&body).unwrap();
    let document = session.packet.documents[0].id.0;

    let response = app
        .oneshot(get(&format!("/documents/{document}"), Some(&link)))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[CONTENT_TYPE], "application/pdf");
    let bytes = to_bytes(response.into_body(), MAX_BODY).await.unwrap();
    assert!(bytes.starts_with(b"%PDF-1.7"));
}

#[tokio::test]
async fn signing_without_the_disclosure_is_a_conflict_the_page_can_name() {
    let (app, link) = app().await;
    let request = Request::post("/sign")
        .header(SIGNING_LINK_HEADER, &link)
        .header(CONTENT_TYPE, "application/json")
        .body(Body::from(
            r#"{"signature":{"kind":"typed","text":"Sarah Chen","style":"script-1"},
                "initials":{"kind":"typed","text":"SC","style":"script-1"},
                "values":{}}"#,
        ))
        .unwrap();

    let response = app.oneshot(request).await.unwrap();

    assert_eq!(response.status(), StatusCode::CONFLICT);
    let body = to_bytes(response.into_body(), MAX_BODY).await.unwrap();
    let refusal: ErrorResponse = serde_json::from_slice(&body).unwrap();
    assert_eq!(refusal.code, ErrorCode::DisclosureRequired);
}

/// Where the web app keeps the server's responses it tests its parsing on.
const WIRE_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../apps/web/src/features/contracts/tests/server-wire.json"
);

/// Give every random id and digest a stable stand-in, numbered in the order
/// it first appears, so the same responses always print the same text.
fn stabilize(value: &mut serde_json::Value, seen: &mut Vec<String>) {
    match value {
        serde_json::Value::String(text) => {
            let is_id = uuid::Uuid::parse_str(text).is_ok();
            let is_digest = text.len() == 64 && text.bytes().all(|byte| byte.is_ascii_hexdigit());
            if !is_id && !is_digest {
                return;
            }
            let position = seen
                .iter()
                .position(|known| known == text)
                .unwrap_or_else(|| {
                    seen.push(text.clone());
                    seen.len() - 1
                });
            *text = if is_id {
                uuid::Uuid::from_u128(position as u128 + 1).to_string()
            } else {
                format!("{:064x}", position + 1)
            };
        }
        serde_json::Value::Array(items) => {
            for item in items {
                stabilize(item, seen);
            }
        }
        serde_json::Value::Object(entries) => {
            for (_, entry) in entries.iter_mut() {
                stabilize(entry, seen);
            }
        }
        _ => {}
    }
}

/// One of every response the web app reads, from a packet that has been
/// through a link taken by the sender, a drawn signature from a known
/// address, mail that never arrived, and completion.
async fn wire_responses() -> String {
    use axum::response::IntoResponse;

    use crate::domain::lifecycle::fixtures::{AVERY, SARAH_TITLE, signing, text, typed};
    use crate::domain::models::{AdoptedSignature, ClientTrace, PacketError, SigningInput};
    use crate::domain::ports::ContractsError;

    let shared = Shared::at(at(SENT_AT));
    let service = shared.service();
    let workspace = service.workspace(AVERY_USER).await.unwrap();
    let mut documents = Vec::new();
    for (name, page_count) in [("Order Form", 2), ("Master Services Agreement", 14)] {
        let upload = DocumentUpload {
            name: name.to_owned(),
            bytes: format!("%PDF-1.7\n{name}").into(),
            page_count,
            source: DocumentSource::Upload,
            converted_from: None,
        };
        documents.push(service.import_document(AVERY_USER, upload).await.unwrap());
    }
    let input = acme_input();
    let draft = service
        .create_draft(
            AVERY_USER,
            NewPacket {
                title: input.title,
                documents: documents.iter().map(|document| document.id).collect(),
                recipients: input.recipients,
                signing_order: input.signing_order,
                database_ids: vec![workspace.databases[0].id],
                company: Some("Acme".to_owned()),
                expiration_days: Some(30),
                reminder_days: Some(3),
            },
        )
        .await
        .unwrap();
    let fields = acme_fields()
        .into_iter()
        .map(|mut field| {
            field.document_id = if field.document_id == ORDER_FORM {
                documents[0].id
            } else {
                documents[1].id
            };
            field
        })
        .collect();
    service
        .save_fields(AVERY_USER, draft.id, fields)
        .await
        .unwrap();
    service.send(AVERY_USER, draft.id).await.unwrap();

    // The invitation never arrives, so the sender takes a link for Sarah.
    shared.world().suppressed.insert(SARAH_EMAIL.to_owned());
    service.deliver_mail(10).await.unwrap();
    let sarah_link = service
        .signing_link(AVERY_USER, draft.id, SARAH)
        .await
        .unwrap();
    let signing_session = service.session(sarah_link.expose()).await.unwrap();

    shared.advance(chrono::Duration::hours(22));
    let trace = ClientTrace {
        user_agent: Some("Mozilla/5.0".to_owned()),
        ip_address: Some("203.0.113.9".to_owned()),
    };
    service
        .record_view(sarah_link.expose(), trace.clone())
        .await
        .unwrap();
    service
        .accept_disclosure(sarah_link.expose())
        .await
        .unwrap();
    let sarah_signs = SigningInput {
        signature: AdoptedSignature::Drawn {
            data_url: "data:image/png;base64,iVBORw0KGgo=".to_owned(),
        },
        ..signing([(SARAH_TITLE, text("VP, Operations"))])
    };
    service
        .sign(sarah_link.expose(), sarah_signs, trace)
        .await
        .unwrap();

    // Read while one signature is in, so the list shows an elided image.
    let listed = service.workspace(AVERY_USER).await.unwrap();
    let changes = service.changes(AVERY_USER, workspace.as_of).await.unwrap();

    shared.advance(chrono::Duration::hours(3));
    let avery_link = service
        .signing_link(AVERY_USER, draft.id, AVERY)
        .await
        .unwrap();
    service
        .accept_disclosure(avery_link.expose())
        .await
        .unwrap();
    let avery_signs = SigningInput {
        signature: typed("Avery Lee"),
        initials: typed("AL"),
        values: Default::default(),
    };
    service
        .sign(avery_link.expose(), avery_signs, ClientTrace::default())
        .await
        .unwrap();
    service.deliver_mail(10).await.unwrap();
    let whole = service.packet(AVERY_USER, draft.id).await.unwrap();
    let completed_link = shared
        .links_sent_to("dana.whitfield@acme.example")
        .remove(0);
    let completed_session = service.session(&completed_link).await.unwrap();

    let refusal = ApiError(ContractsError::Packet(PacketError::FieldsIncomplete {
        field_ids: vec![SARAH_TITLE],
    }))
    .into_response();
    let refusal_body = to_bytes(refusal.into_body(), MAX_BODY).await.unwrap();
    let refusal: serde_json::Value = serde_json::from_slice(&refusal_body).unwrap();

    let mut responses = serde_json::json!({
        "workspace": listed,
        "changes": changes,
        "packet": whole,
        "signingSession": signing_session,
        "completedSession": completed_session,
        "refusal": refusal,
    });
    stabilize(&mut responses, &mut Vec::new());
    format!("{}\n", serde_json::to_string_pretty(&responses).unwrap())
}

/// The web app tests its parsing against a copy of what this server really
/// sends. If a response's shape changes, this fails until the copy is
/// renewed, and the web app's own test then says whether it still reads it.
#[tokio::test]
async fn the_responses_the_web_app_tests_against_are_what_the_server_sends() {
    let current = wire_responses().await;

    let kept = std::fs::read_to_string(WIRE_FIXTURE).unwrap_or_default();

    assert!(
        kept == current,
        "the server's responses changed. Renew the web app's copy with \
         `cargo test -p contracts renew_the_web_apps_copy -- --ignored`, \
         then run the web app's Contracts tests."
    );
}

/// Rewrites the web app's copy of the server's responses.
#[tokio::test]
#[ignore = "run by hand to renew the web app's copy of the server's responses"]
async fn renew_the_web_apps_copy_of_the_servers_responses() {
    std::fs::write(WIRE_FIXTURE, wire_responses().await).unwrap();
}
