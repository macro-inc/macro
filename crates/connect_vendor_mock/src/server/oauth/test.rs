use super::{is_metadata_document_url, valid_redirect_uri};

#[test]
fn redirect_uris_are_https_or_loopback_http() {
    for uri in [
        "https://connect.example/v1/oauth/callback",
        "http://127.0.0.1:8080/callback",
        "http://localhost/callback",
    ] {
        assert!(valid_redirect_uri(uri), "{uri}");
    }
    for uri in [
        "http://connect.example/callback",
        "https://connect.example/callback#fragment",
        "javascript:alert(1)",
        "/callback",
    ] {
        assert!(!valid_redirect_uri(uri), "{uri}");
    }
}

#[test]
fn a_metadata_document_client_id_is_an_https_or_loopback_url_with_a_path() {
    for client_id in [
        "https://connect.example/oauth/client.json",
        "http://localhost:8080/v1/oauth/client-metadata.json",
        "http://127.0.0.1:8080/v1/oauth/client-metadata.json",
    ] {
        assert!(is_metadata_document_url(client_id), "{client_id}");
    }
    for client_id in [
        "https://connect.example",
        "http://connect.example/client.json",
        "http://localhost:8080/",
        "mock-client-1",
    ] {
        assert!(!is_metadata_document_url(client_id), "{client_id}");
    }
}
