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

use super::error::{ErrorCode, ErrorResponse};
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
