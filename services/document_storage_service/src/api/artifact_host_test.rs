//! DSS decides between the artifact content router and its API by the
//! `Host` header alone, the header the load balancer routes on: a URI
//! authority (an absolute-form request line) that names another host is
//! refused, so neither a content host reaches the API at its root paths nor
//! the API host serves artifact content.

use std::sync::Arc;

use artifacts_core::api::ArtifactsApi;
use artifacts_core::error::ArtifactError;
use artifacts_core::models::{
    Artifact, ArtifactVersion, ArtifactView, CreateArtifact, FileContent, PageInput, ServedFile,
    VersionNumber, VersionSummary,
};
use artifacts_core::origins::ContentOrigins;
use axum::body::Body;
use axum::http::{StatusCode, Version, header};
use axum::routing::get;
use chrono::{DateTime, Utc};
use entity_access_core::models::EntityAccessReceipt;
use http_body_util::BodyExt as _;
use model_owner::CreationPrincipal;
use permissions_types::share_permission::access_level::{EditAccessLevel, ViewAccessLevel};
use tower::ServiceExt as _;

use super::*;

const DOCUMENT: &str = "0190f5a0-0000-7000-8000-000000000002";
const CONTENT_HOST: &str = "artifacts.example.com";
const API_HOST: &str = "api.example.com";
const API_BODY: &str = "api";

/// Serves one page, `/t/good/`, for `DOCUMENT`.
struct OnePage(ContentOrigins);

impl ArtifactsApi for OnePage {
    fn origins(&self) -> &ContentOrigins {
        &self.0
    }

    async fn create(
        &self,
        _: &CreationPrincipal,
        _: CreateArtifact,
        _: DateTime<Utc>,
    ) -> Result<Artifact, ArtifactError> {
        unreachable!("only content is served here")
    }

    async fn publish(
        &self,
        _: &EntityAccessReceipt<EditAccessLevel>,
        _: VersionNumber,
        _: PageInput,
        _: DateTime<Utc>,
    ) -> Result<ArtifactVersion, ArtifactError> {
        unreachable!("only content is served here")
    }

    async fn restore(
        &self,
        _: &EntityAccessReceipt<EditAccessLevel>,
        _: VersionNumber,
        _: VersionNumber,
        _: Option<String>,
        _: DateTime<Utc>,
    ) -> Result<ArtifactVersion, ArtifactError> {
        unreachable!("only content is served here")
    }

    async fn artifact(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Artifact, ArtifactError> {
        unreachable!("only content is served here")
    }

    async fn versions(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Vec<VersionSummary>, ArtifactError> {
        unreachable!("only content is served here")
    }

    async fn version(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
        _: VersionNumber,
    ) -> Result<ArtifactVersion, ArtifactError> {
        unreachable!("only content is served here")
    }

    async fn files(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
        _: VersionNumber,
    ) -> Result<Vec<FileContent>, ArtifactError> {
        unreachable!("only content is served here")
    }

    async fn view(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
        _: Option<VersionNumber>,
        _: Option<String>,
        _: DateTime<Utc>,
    ) -> Result<ArtifactView, ArtifactError> {
        unreachable!("only content is served here")
    }

    async fn content(
        &self,
        document_id: &str,
        token: &str,
        path: &str,
        _: DateTime<Utc>,
    ) -> Result<ServedFile, ArtifactError> {
        if document_id != DOCUMENT || token != "good" || !path.is_empty() {
            return Err(ArtifactError::NotFound);
        }
        Ok(ServedFile {
            bytes: b"page".to_vec().into(),
            content_type: "text/html; charset=utf-8".to_owned(),
            etag: "abc".to_owned(),
        })
    }
}

/// DSS's routes as `mount_routes` mounts them (at the root and under
/// `/dss`), each a stand-in answering `API_BODY`, behind the content layer.
fn app() -> Router {
    let api = Router::new().route("/documents/{id}", get(|| async { API_BODY }));
    let service = Arc::new(OnePage(ContentOrigins::new(
        "https",
        CONTENT_HOST,
        vec!["https://app.example.com".to_owned()],
    )));
    serve_artifact_content_by_host(mount_routes(api, Router::new()), service)
}

fn artifact_host() -> String {
    format!("{DOCUMENT}.{CONTENT_HOST}")
}

/// The status and body DSS answers `uri` with, sent as `version` with
/// `host` as its `Host` header, if any.
async fn send(uri: &str, version: Version, host: Option<&str>) -> (StatusCode, String) {
    let mut request = axum::http::Request::get(uri).version(version);
    if let Some(host) = host {
        request = request.header(header::HOST, host);
    }
    let response = app()
        .oneshot(request.body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(body.to_vec()).unwrap())
}

#[tokio::test]
async fn a_content_host_never_reaches_the_api_whatever_the_uri_names() {
    let host = artifact_host();
    for path in [
        format!("/documents/{DOCUMENT}"),
        format!("/dss/documents/{DOCUMENT}"),
    ] {
        let (status, body) = send(
            &format!("http://{API_HOST}{path}"),
            Version::HTTP_11,
            Some(&host),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}");
        assert_ne!(body, API_BODY, "{path}");

        // Even when the URI names the content host, its API paths are not
        // the API's.
        let (status, body) = send(
            &format!("http://{host}{path}"),
            Version::HTTP_11,
            Some(&host),
        )
        .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert_ne!(body, API_BODY, "{path}");
    }

    let (status, body) = send("/t/good/", Version::HTTP_11, Some(&host)).await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "page"));

    let (status, body) = send(
        &format!("http://{host}/t/good/"),
        Version::HTTP_11,
        Some(&host),
    )
    .await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "page"));
}

#[tokio::test]
async fn the_api_host_never_serves_artifact_content() {
    let host = artifact_host();
    let (status, body) = send(
        &format!("http://{host}/t/good/"),
        Version::HTTP_11,
        Some(API_HOST),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_ne!(body, "page");

    let (status, body) = send(
        &format!("http://{API_HOST}/documents/{DOCUMENT}"),
        Version::HTTP_11,
        Some(API_HOST),
    )
    .await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, API_BODY));

    let (status, body) = send(
        &format!("/dss/documents/{DOCUMENT}"),
        Version::HTTP_11,
        Some(API_HOST),
    )
    .await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, API_BODY));

    // An authority that differs only where no content host is involved
    // leaves the API request to the API, by its Host header.
    let (status, body) = send(
        &format!("https://{API_HOST}:443/documents/{DOCUMENT}"),
        Version::HTTP_2,
        Some(API_HOST),
    )
    .await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, API_BODY));
}

#[tokio::test]
async fn a_missing_host_header_never_lets_the_uri_choose() {
    let host = artifact_host();
    // HTTP/1.1 requires a Host header; an absolute-form URI does not stand
    // in for it.
    let (status, body) = send(
        &format!("http://{host}/documents/{DOCUMENT}"),
        Version::HTTP_11,
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_ne!(body, API_BODY);

    // HTTP/2 names its host only in `:authority`.
    let (status, body) = send(&format!("https://{host}/t/good/"), Version::HTTP_2, None).await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "page"));

    // No host at all is the API's, as before.
    let (status, body) = send(&format!("/documents/{DOCUMENT}"), Version::HTTP_11, None).await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, API_BODY));
}
