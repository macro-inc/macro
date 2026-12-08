use reqwest::{
    header::{HeaderMap, HeaderValue},
    redirect::Policy,
};

pub mod copy_document;
pub mod delete;
pub mod document_state;
pub mod exists;
pub mod get_raw;
pub mod initialize;
pub mod metadata;
pub mod surface;
pub mod wakeup;

pub(crate) static INTERNAL_ACCESS_HEADER: &str = "x-internal-auth-key";

#[allow(dead_code)]
#[derive(Clone)]
pub struct SyncServiceClient {
    url: String,
    client: reqwest::Client,
}

impl SyncServiceClient {
    pub fn new(internal_auth_key: String, url: String) -> Self {
        Self::with_redirect_policy(internal_auth_key, url, Policy::default())
    }

    /// Build a credentialed client that sends requests only to the configured origin.
    pub fn new_without_redirects(internal_auth_key: String, url: String) -> Self {
        Self::with_redirect_policy(internal_auth_key, url, Policy::none())
    }

    fn with_redirect_policy(internal_auth_key: String, url: String, redirect: Policy) -> Self {
        let mut headers = HeaderMap::new();
        headers.insert(
            INTERNAL_ACCESS_HEADER,
            sensitive_auth_header(&internal_auth_key),
        );

        let client = {
            let mut builder = reqwest::Client::builder()
                .default_headers(headers)
                .redirect(redirect);
            if is_local_https(&url) {
                let ca = reqwest::Certificate::from_pem(include_bytes!(
                    "../../../../../infra/local/certs/ca.pem"
                ))
                .expect("checked-in local CA must be valid PEM");
                builder = builder.add_root_certificate(ca);
            }
            builder.build().unwrap()
        };

        Self { url, client }
    }
}

fn is_local_https(url: &str) -> bool {
    url.starts_with("https://localhost:")
        || url.starts_with("https://localhost/")
        || url == "https://localhost"
        || url.starts_with("https://127.0.0.1:")
        || url.starts_with("https://127.0.0.1/")
}

fn sensitive_auth_header(internal_auth_key: &str) -> HeaderValue {
    let mut value = HeaderValue::from_str(internal_auth_key)
        .expect("internal auth key must be a valid HTTP header value");
    value.set_sensitive(true);
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead as _, BufReader, Write as _};

    #[test]
    fn internal_key_is_sensitive_in_diagnostics() {
        let key = sensitive_auth_header("dummy-internal-key");
        assert!(key.is_sensitive());
        assert!(!format!("{key:?}").contains("dummy-internal-key"));
    }

    #[tokio::test]
    async fn credentialed_client_does_not_follow_redirects() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind HTTP fixture");
        let address = listener.local_addr().expect("fixture address");
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept request");
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .expect("set read timeout");
            let mut reader = BufReader::new(&mut stream);
            let mut request = Vec::new();
            loop {
                let mut line = String::new();
                assert!(reader.read_line(&mut line).expect("read fixture request") > 0);
                if line == "\r\n" {
                    break;
                }
                request.push(line);
            }
            assert!(
                request
                    .iter()
                    .any(|line| line == "x-internal-auth-key: dummy-internal-key\r\n")
            );
            stream.write_all(b"HTTP/1.1 307 Temporary Redirect\r\nLocation: http://127.0.0.1:1/redirected\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .expect("send redirect response");
        });

        let url = format!("http://{address}");
        let client = SyncServiceClient::new_without_redirects("dummy-internal-key".into(), url);
        let error = client
            .exists("document")
            .await
            .expect_err("redirect must fail the existence probe");
        assert!(error.to_string().contains("307"));
        server.join().expect("fixture request assertions");
    }
}
