use super::*;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const FILE: &[u8] = b"0123456789abcdefghij";

fn client(server: &MockServer) -> StaticFileServiceClient {
    StaticFileServiceClient::new("key".into(), server.uri())
}

#[test]
fn content_range_names_the_whole_length() {
    assert_eq!(content_range_total("bytes 0-9/20"), Some(20));
    assert_eq!(content_range_total("bytes */20"), Some(20));
    assert_eq!(content_range_total("bytes 0-9/*"), None);
    assert_eq!(content_range_total("items 0-9/20"), None);
}

#[tokio::test]
async fn a_range_reads_only_that_part() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/file/f"))
        .and(header("range", "bytes=4-7"))
        .respond_with(
            ResponseTemplate::new(206)
                .insert_header("content-range", "bytes 4-7/20")
                .set_body_bytes(&FILE[4..8]),
        )
        .mount(&server)
        .await;
    let range = client(&server).read_file_range("f", 4, 4).await.unwrap();
    assert_eq!(range.bytes.as_ref(), b"4567");
    assert_eq!(range.total_len, Some(20));
}

#[tokio::test]
async fn a_server_that_ignores_ranges_is_read_only_as_far_as_the_range() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/file/f"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(FILE))
        .mount(&server)
        .await;
    let range = client(&server).read_file_range("f", 4, 4).await.unwrap();
    assert_eq!(range.bytes.as_ref(), b"4567");
    assert_eq!(range.total_len, Some(20));
}

#[tokio::test]
async fn a_range_past_the_end_is_empty() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/file/f"))
        .respond_with(ResponseTemplate::new(416).insert_header("content-range", "bytes */20"))
        .mount(&server)
        .await;
    let range = client(&server).read_file_range("f", 40, 4).await.unwrap();
    assert!(range.bytes.is_empty());
    assert_eq!(range.total_len, Some(20));
}

#[tokio::test]
async fn a_missing_file_is_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    assert!(client(&server).read_file_range("f", 0, 4).await.is_err());
}
