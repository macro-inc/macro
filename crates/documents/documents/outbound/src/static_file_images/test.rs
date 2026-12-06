use super::*;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PREFIX: &str = "presentation-0199d6b2-7c8e-7b0e-9a6f-3c2f4a1b5d6e-";
const PNG_BYTES: &[u8] = b"\x89PNG\r\n\x1a\n";

async fn file_with(file_name: &str, content_type: &str) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/internal/file/metadata/f1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "file_id": "f1",
            "content_type": content_type,
            "is_uploaded": true,
            "extension_data": null,
            "file_name": file_name,
            "owner_id": "macro|someone@example.com",
            "s3_key": "f1",
        })))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/file/f1"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(PNG_BYTES))
        .mount(&server)
        .await;
    server
}

fn store(server: &MockServer) -> StaticFileRenderedImages {
    StaticFileRenderedImages::new(StaticFileServiceClient::new("key".into(), server.uri()))
}

#[tokio::test]
async fn a_png_with_the_prefix_is_read() {
    let server = file_with(&format!("{PREFIX}slides-1.png"), "image/png").await;

    let png = store(&server).read_png("f1", PREFIX).await.unwrap();

    assert_eq!(png.as_deref(), Some(PNG_BYTES));
}

#[tokio::test]
async fn a_png_named_for_another_document_is_not_read() {
    let server = file_with("presentation-other-document-slides-1.png", "image/png").await;

    assert_eq!(store(&server).read_png("f1", PREFIX).await.unwrap(), None);
}

#[tokio::test]
async fn a_file_that_is_not_a_png_is_not_read() {
    let server = file_with(&format!("{PREFIX}slides-1.png"), "text/html").await;

    assert_eq!(store(&server).read_png("f1", PREFIX).await.unwrap(), None);
}

#[tokio::test]
async fn a_missing_file_is_none() {
    let server = MockServer::start().await;

    assert_eq!(store(&server).read_png("f1", PREFIX).await.unwrap(), None);
}
