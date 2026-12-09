use axum::body::to_bytes;
use axum::http::Request as HttpRequest;
use entity_access_core::models::EntityAccessReceipt;
use model_owner::CreationPrincipal;
use permissions_types::share_permission::access_level::{EditAccessLevel, ViewAccessLevel};

use super::*;
use artifacts_core::models::{
    Artifact, ArtifactVersion, ArtifactView, CreateArtifact, FileContent, PageInput, ServedFile,
    VersionNumber, VersionSummary,
};
use artifacts_core::origins::ContentOrigins;

const DOCUMENT: &str = "0190f5a0-0000-7000-8000-000000000001";

/// Serves one page for the token `good`.
struct OnePage {
    origins: ContentOrigins,
}

impl ArtifactsApi for OnePage {
    fn origins(&self) -> &ContentOrigins {
        &self.origins
    }

    async fn create(
        &self,
        _: &CreationPrincipal,
        _: CreateArtifact,
        _: chrono::DateTime<Utc>,
    ) -> Result<Artifact, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn publish(
        &self,
        _: &EntityAccessReceipt<EditAccessLevel>,
        _: VersionNumber,
        _: PageInput,
        _: chrono::DateTime<Utc>,
    ) -> Result<ArtifactVersion, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn restore(
        &self,
        _: &EntityAccessReceipt<EditAccessLevel>,
        _: VersionNumber,
        _: VersionNumber,
        _: Option<String>,
        _: chrono::DateTime<Utc>,
    ) -> Result<ArtifactVersion, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn artifact(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Artifact, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn versions(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<Vec<VersionSummary>, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn version(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
        _: VersionNumber,
    ) -> Result<ArtifactVersion, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn files(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
        _: VersionNumber,
    ) -> Result<Vec<FileContent>, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn view(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
        _: Option<VersionNumber>,
        _: Option<String>,
        _: chrono::DateTime<Utc>,
    ) -> Result<ArtifactView, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn content(
        &self,
        document_id: &str,
        token: &str,
        path: &str,
        _: chrono::DateTime<Utc>,
    ) -> Result<ServedFile, ArtifactError> {
        if document_id != DOCUMENT || token != "good" {
            return Err(ArtifactError::InvalidToken);
        }
        let content_type = match path {
            "" | "index.html" => "text/html; charset=utf-8",
            "app.js" => "text/javascript; charset=utf-8",
            _ => return Err(ArtifactError::NotFound),
        };
        Ok(ServedFile {
            bytes: bytes::Bytes::from_static(b"body"),
            content_type: content_type.to_owned(),
            etag: "abc".to_owned(),
        })
    }
}

fn service() -> Arc<OnePage> {
    Arc::new(OnePage {
        origins: ContentOrigins::new(
            "https",
            "artifacts.example.com",
            vec!["https://macro.com".to_owned()],
        ),
    })
}

async fn get(host: &str, path: &str, headers: &[(&str, &str)]) -> Response {
    let mut request = HttpRequest::get(path).header(header::HOST, host);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    serve(service(), request.body(Body::empty()).unwrap()).await
}

fn artifact_host() -> String {
    format!("{DOCUMENT}.artifacts.example.com")
}

#[tokio::test]
async fn a_page_is_served_with_its_policy_to_the_frame() {
    let response = get(
        &artifact_host(),
        "/t/good/",
        &[("sec-fetch-dest", "iframe")],
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let policy = response.headers()["content-security-policy"]
        .to_str()
        .unwrap();
    assert_eq!(
        policy
            .split(';')
            .map(str::trim)
            .find(|directive| directive.starts_with("frame-ancestors ")),
        Some("frame-ancestors https://frame.artifacts.example.com https://macro.com")
    );
    assert!(policy.contains("form-action 'none'"));
    assert_eq!(response.headers()[header::ETAG], "\"abc\"");
    assert_eq!(
        to_bytes(response.into_body(), 1024).await.unwrap(),
        "body".as_bytes()
    );
}

#[tokio::test]
async fn a_page_is_never_shown_top_level() {
    let response = get(
        &artifact_host(),
        "/t/good/index.html",
        &[("sec-fetch-dest", "document")],
    )
    .await;
    assert_eq!(response.status(), StatusCode::FORBIDDEN);

    let script = get(
        &artifact_host(),
        "/t/good/app.js",
        &[("sec-fetch-dest", "document")],
    )
    .await;
    assert_eq!(script.status(), StatusCode::OK);
}

#[tokio::test]
async fn a_bad_token_or_missing_file_is_refused() {
    assert_eq!(
        get(&artifact_host(), "/t/bad/index.html", &[])
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        get(&artifact_host(), "/t/good/missing.css", &[])
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        get(&artifact_host(), "/index.html", &[]).await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn a_matching_etag_is_not_modified() {
    let response = get(
        &artifact_host(),
        "/t/good/app.js",
        &[("if-none-match", "\"abc\"")],
    )
    .await;
    assert_eq!(response.status(), StatusCode::NOT_MODIFIED);
}

#[tokio::test]
async fn the_runtime_stub_is_served_on_every_artifact_origin() {
    let response = get(&artifact_host(), "/__macro/runtime/1.js", &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    assert!(
        String::from_utf8(body.to_vec())
            .unwrap()
            .contains("window.macro")
    );

    assert_eq!(
        get(&artifact_host(), "/__macro/runtime/9.js", &[])
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn the_frame_document_holds_only_its_artifact() {
    let response = get(
        "frame.artifacts.example.com",
        &format!("/{DOCUMENT}"),
        &[("sec-fetch-dest", "iframe")],
    )
    .await;
    assert_eq!(response.status(), StatusCode::OK);
    let policy = response.headers()["content-security-policy"]
        .to_str()
        .unwrap();
    assert!(policy.contains(&format!(
        "frame-src https://{DOCUMENT}.artifacts.example.com;"
    )));
    assert!(policy.contains("frame-ancestors https://macro.com"));

    let top_level = get(
        "frame.artifacts.example.com",
        &format!("/{DOCUMENT}"),
        &[("sec-fetch-dest", "document")],
    )
    .await;
    assert_eq!(top_level.status(), StatusCode::FORBIDDEN);

    assert_eq!(
        get("frame.artifacts.example.com", "/not-a-document", &[])
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn other_hosts_and_methods_are_refused() {
    assert_eq!(
        get("other.artifacts.example.com", "/t/good/", &[])
            .await
            .status(),
        StatusCode::NOT_FOUND
    );

    let post = HttpRequest::post("/t/good/")
        .header(header::HOST, artifact_host())
        .body(Body::empty())
        .unwrap();
    assert_eq!(
        serve(service(), post).await.status(),
        StatusCode::METHOD_NOT_ALLOWED
    );
}
