use std::sync::Mutex;

use async_trait::async_trait;

use super::*;
use crate::model::{Body, ClientId};

fn client(auth: ClientAuth) -> OAuthClient {
    OAuthClient {
        id: ClientId("c".into()),
        secret: Some(Secret("s".into())),
        auth,
    }
}

#[test]
fn a_basic_client_secret_header_is_sensitive() {
    let url = Url::parse("https://auth.example.com/token").unwrap();
    let req = form_request(&url, &client(ClientAuth::Basic), &[("grant_type", "x")]).unwrap();
    let header = &req.headers()[http::header::AUTHORIZATION];
    assert!(header.is_sensitive());
    assert!(header.to_str().unwrap().starts_with("Basic "));
}

/// Answers every request with one fixed body.
struct Answer(u16, &'static str, Mutex<u32>);

#[async_trait]
impl Transport for Answer {
    async fn send(&self, _: http::Request<Bytes>) -> Result<http::Response<Bytes>> {
        *self.2.lock().unwrap() += 1;
        Ok(http::Response::builder()
            .status(self.0)
            .body(Bytes::from_static(self.1.as_bytes()))
            .unwrap())
    }

    async fn stream(&self, _: http::Request<Bytes>) -> Result<http::Response<Body>> {
        Err(Error::Unavailable)
    }
}

async fn ask(status: u16, body: &'static str) -> Result<TokenOutcome> {
    let url = Url::parse("https://auth.example.com/token").unwrap();
    let http = Answer(status, body, Mutex::new(0));
    token_request(
        &http,
        &url,
        &client(ClientAuth::None),
        &[("grant_type", "x")],
    )
    .await
}

#[tokio::test]
async fn expires_in_may_be_a_number_or_a_numeric_string() {
    for (body, want) in [
        (
            r#"{"access_token":"a","token_type":"bearer","expires_in":60}"#,
            Some(1_060),
        ),
        (
            r#"{"access_token":"a","token_type":"bearer","expires_in":"60"}"#,
            Some(1_060),
        ),
        (
            r#"{"access_token":"a","token_type":"bearer","expires_in":"soon"}"#,
            None,
        ),
        (r#"{"access_token":"a","token_type":"bearer"}"#, None),
    ] {
        let Ok(TokenOutcome::Issued(token)) = ask(200, body).await else {
            panic!("{body}: expected a token")
        };
        assert_eq!(
            token.credential(None, 1_000).expires_at(),
            Some(want).flatten(),
            "{body}"
        );
    }
}

#[tokio::test]
async fn an_unreadable_2xx_token_answer_is_unavailable_not_bad_input() {
    for body in ["<html>oops</html>", r#"{"token_type":"bearer"}"#, ""] {
        assert!(
            matches!(ask(200, body).await, Err(Error::Unavailable)),
            "{body}"
        );
    }
    assert!(
        matches!(
            ask(200, r#"{"access_token":"a","token_type":"mac"}"#).await,
            Err(Error::Invalid(_))
        ),
        "a definite non-Bearer token is still refused as such"
    );
}

#[tokio::test]
async fn the_granted_scopes_are_read_when_the_server_names_them() {
    let Ok(TokenOutcome::Issued(token)) = ask(
        200,
        r#"{"access_token":"a","token_type":"Bearer","scope":"files:read  offline_access"}"#,
    )
    .await
    else {
        panic!("expected a token")
    };
    assert_eq!(
        token.scopes(),
        Some(vec![
            Scope("files:read".into()),
            Scope("offline_access".into())
        ])
    );
    let Ok(TokenOutcome::Issued(token)) =
        ask(200, r#"{"access_token":"a","token_type":"Bearer"}"#).await
    else {
        panic!("expected a token")
    };
    assert_eq!(token.scopes(), None);
}

#[tokio::test]
async fn a_busy_or_failing_token_endpoint_is_unavailable_not_a_refusal() {
    for status in [429, 500, 503] {
        assert!(
            matches!(
                ask(status, r#"{"error":"invalid_grant"}"#).await,
                Err(Error::Unavailable)
            ),
            "{status}"
        );
    }
    let Ok(TokenOutcome::Refused(error, _)) = ask(400, r#"{"error":"invalid_grant"}"#).await else {
        panic!("a 400 is a refusal")
    };
    assert_eq!(error, "invalid_grant");
}
