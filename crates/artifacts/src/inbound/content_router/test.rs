use axum::body::to_bytes;
use axum::http::Request as HttpRequest;
use databases::domain::models::{AppliedOps, OpBatch};
use entity_access::domain::models::{AdminTeamRole, EntityAccessReceipt, MemberTeamRole};
use model_owner::CreationPrincipal;
use models_permissions::share_permission::access_level::{
    CommentAccessLevel, EditAccessLevel, OwnerAccessLevel, ViewAccessLevel,
};

use super::*;
use crate::domain::models::{
    Artifact, ArtifactVersion, ArtifactView, CreateArtifact, FileContent, OpenReport, PageInput,
    ReportDecision, ServedFile, TeamArtifactSettings, VersionNumber, VersionSummary, VisitorView,
};
use crate::domain::origins::ContentOrigins;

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

    async fn audience(
        &self,
        _: &EntityAccessReceipt<ViewAccessLevel>,
    ) -> Result<crate::domain::models::Audience, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn apply_database_rows(
        &self,
        _: &EntityAccessReceipt<CommentAccessLevel>,
        _: OpBatch,
    ) -> Result<AppliedOps, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn visitor_view(
        &self,
        _: &str,
        _: Option<String>,
        _: chrono::DateTime<Utc>,
    ) -> Result<VisitorView, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn preview_visitor_view(
        &self,
        _: &EntityAccessReceipt<OwnerAccessLevel>,
        _: Option<String>,
        _: chrono::DateTime<Utc>,
    ) -> Result<VisitorView, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn report(&self, _: &str, _: String) -> Result<(), ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn team_settings(
        &self,
        _: &EntityAccessReceipt<MemberTeamRole>,
    ) -> Result<TeamArtifactSettings, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn update_team_settings(
        &self,
        _: &EntityAccessReceipt<AdminTeamRole>,
        _: TeamArtifactSettings,
    ) -> Result<TeamArtifactSettings, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn open_reports(
        &self,
        _: &EntityAccessReceipt<AdminTeamRole>,
    ) -> Result<Vec<OpenReport>, ArtifactError> {
        unreachable!("the content router only serves")
    }

    async fn review_reports(
        &self,
        _: &EntityAccessReceipt<AdminTeamRole>,
        _: &str,
        _: ReportDecision,
    ) -> Result<(), ArtifactError> {
        unreachable!("the content router only serves")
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
    assert!(policy.contains("frame-ancestors https://frame.artifacts.example.com;"));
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
async fn the_stylesheet_and_its_font_are_served_on_every_artifact_origin() {
    let response = get(&artifact_host(), "/__macro/styles/1.css", &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/css; charset=utf-8"
    );
    let body = to_bytes(response.into_body(), 256 * 1024).await.unwrap();
    let sheet = String::from_utf8(body.to_vec()).unwrap();
    // The font it names resolves against the sheet's own path.
    assert!(sheet.contains("url(../fonts/inter-latin-1.woff2)"));

    let font = get(&artifact_host(), "/__macro/fonts/inter-latin-1.woff2", &[]).await;
    assert_eq!(font.status(), StatusCode::OK);
    assert_eq!(font.headers()[header::CONTENT_TYPE], "font/woff2");
    let body = to_bytes(font.into_body(), 256 * 1024).await.unwrap();
    assert!(body.starts_with(b"wOF2"));

    for path in ["/__macro/styles/2.css", "/__macro/fonts/other.woff2"] {
        assert_eq!(
            get(&artifact_host(), path, &[]).await.status(),
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
}

#[tokio::test]
async fn the_components_script_is_served_on_every_artifact_origin() {
    let response = get(&artifact_host(), "/__macro/components/1.js", &[]).await;
    assert_eq!(response.status(), StatusCode::OK);
    let headers = response.headers();
    assert_eq!(
        headers[header::CONTENT_TYPE],
        "text/javascript; charset=utf-8"
    );
    assert_eq!(headers["content-security-policy"], "default-src 'none'");
    assert_eq!(headers[header::VARY], "accept-encoding");
    assert!(!headers.contains_key(header::CONTENT_ENCODING));
    let body = to_bytes(response.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    let source = String::from_utf8(body.to_vec()).unwrap();
    assert!(source.contains("macro-button"));

    // A client that takes gzip gets the same script gzipped.
    let gzipped = get(
        &artifact_host(),
        "/__macro/components/1.js",
        &[("accept-encoding", "br, gzip;q=0.8")],
    )
    .await;
    assert_eq!(gzipped.headers()[header::CONTENT_ENCODING], "gzip");
    let body = to_bytes(gzipped.into_body(), 4 * 1024 * 1024)
        .await
        .unwrap();
    assert!(body.starts_with(&[0x1f, 0x8b]));
    assert!(body.len() < source.len() / 3);

    let refused = get(
        &artifact_host(),
        "/__macro/components/1.js",
        &[("accept-encoding", "gzip;q=0")],
    )
    .await;
    assert!(!refused.headers().contains_key(header::CONTENT_ENCODING));

    assert_eq!(
        get(&artifact_host(), "/__macro/components/2.js", &[])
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

#[test]
fn gzip_is_taken_when_named_or_through_a_wildcard_and_not_refused() {
    let accepts = |value: &str| {
        let mut headers = HeaderMap::new();
        headers.insert(
            header::ACCEPT_ENCODING,
            HeaderValue::from_str(value).unwrap(),
        );
        accepts_gzip(&headers)
    };
    assert!(accepts("gzip"));
    assert!(accepts("br, GZIP ; q=0.5"));
    assert!(accepts("x-gzip"));
    assert!(accepts("*"));
    assert!(!accepts("gzip;q=0"));
    assert!(!accepts("*, gzip;q=0.0"));
    assert!(!accepts("*;q=0"));
    assert!(!accepts("br, identity"));
    assert!(!accepts(""));
    assert!(!accepts("gzip;;"));
}
