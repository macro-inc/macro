use super::*;
use http_body_util::{BodyExt as _, Full};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

/// A proxied answer: `status`, with `location` when given.
fn answer(status: u16, location: Option<&str>) -> http::Response<connector_client::Body> {
    let mut builder = http::Response::builder().status(status);
    if let Some(location) = location {
        builder = builder.header(header::LOCATION, location);
    }
    builder
        .body(
            Full::new(Bytes::new())
                .map_err(|never| match never {})
                .boxed_unsync(),
        )
        .unwrap()
}

/// The headers a caller's request carried, credentials among them.
fn caller_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(header::AUTHORIZATION, "DPoP grant-token".parse().unwrap());
    headers.insert("dpop", "a-proof".parse().unwrap());
    headers.insert(header::COOKIE, "session=1".parse().unwrap());
    headers.insert(header::PROXY_AUTHORIZATION, "Basic x".parse().unwrap());
    headers.insert(header::ACCEPT, "application/octet-stream".parse().unwrap());
    headers
}

fn asked() -> Url {
    Url::parse("https://graph.example.com/v1.0/me/drive/items/1/content").unwrap()
}

async fn body_of(response: http::Response<connector_client::Body>) -> Bytes {
    response.into_body().collect().await.unwrap().to_bytes()
}

fn refusal(error: &Report) -> Option<&RedirectRefusal> {
    error.downcast_current_context::<RedirectRefusal>()
}

/// A redirect to another host is followed, carrying none of the grant's
/// or the caller's credentials, and the caller's other headers.
#[tokio::test]
async fn a_cross_host_redirect_carries_no_credentials() {
    let storage = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/file"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(b"file bytes".to_vec()))
        .mount(&storage)
        .await;
    // Another host than the asked URL's: `localhost`, not the address.
    let location = format!(
        "http://localhost:{}/file?tempauth=sig",
        storage.address().port()
    );
    let redirects = VendorRedirects::new(AddressPolicy::AnyAddress).unwrap();

    let response = redirects
        .follow(
            &asked(),
            &Method::GET,
            &caller_headers(),
            &Bytes::new(),
            answer(302, Some(&location)),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(body_of(response).await, Bytes::from_static(b"file bytes"));
    let sent = &storage.received_requests().await.unwrap()[0];
    for name in ["authorization", "dpop", "cookie", "proxy-authorization"] {
        assert!(!sent.headers.contains_key(name), "{name} was sent");
    }
    assert_eq!(sent.headers["accept"], "application/octet-stream");
    assert_eq!(sent.url.query(), Some("tempauth=sig"));
}

/// A `Location` naming a private address is refused, as an IP literal and
/// as a name that resolves to one.
#[tokio::test]
async fn a_redirect_to_a_private_address_is_refused() {
    let storage = MockServer::start().await;
    let redirects = VendorRedirects::new(AddressPolicy::PublicOnly).unwrap();
    for location in [
        "https://127.0.0.1/file".to_owned(),
        "https://10.0.0.7/file".to_owned(),
        format!("https://localhost:{}/file", storage.address().port()),
    ] {
        let error = redirects
            .follow(
                &asked(),
                &Method::GET,
                &caller_headers(),
                &Bytes::new(),
                answer(302, Some(&location)),
            )
            .await
            .unwrap_err();
        assert!(
            matches!(refusal(&error), Some(RedirectRefusal::NonPublic)),
            "{location}: {error:?}"
        );
    }
    assert!(storage.received_requests().await.unwrap().is_empty());
}

/// Outside a local stack a redirect must stay on https.
#[tokio::test]
async fn a_redirect_off_https_is_refused() {
    let redirects = VendorRedirects::new(AddressPolicy::PublicOnly).unwrap();
    let error = redirects
        .follow(
            &asked(),
            &Method::GET,
            &HeaderMap::new(),
            &Bytes::new(),
            answer(302, Some("http://storage.example.com/file")),
        )
        .await
        .unwrap_err();
    assert!(matches!(refusal(&error), Some(RedirectRefusal::NotHttps)));
}

/// A redirect loop stops after [`MAX_HOPS`] hops.
#[tokio::test]
async fn redirects_stop_after_the_hop_limit() {
    let storage = MockServer::start().await;
    let again = format!("{}/again", storage.uri());
    Mock::given(path("/again"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", again.as_str()))
        .mount(&storage)
        .await;
    let redirects = VendorRedirects::new(AddressPolicy::AnyAddress).unwrap();

    let error = redirects
        .follow(
            &asked(),
            &Method::GET,
            &HeaderMap::new(),
            &Bytes::new(),
            answer(302, Some(&again)),
        )
        .await
        .unwrap_err();

    assert!(matches!(
        refusal(&error),
        Some(RedirectRefusal::TooManyHops)
    ));
    assert_eq!(storage.received_requests().await.unwrap().len(), MAX_HOPS);
}

/// 303 after a POST continues as a GET without the body; 307 keeps both.
#[tokio::test]
async fn see_other_becomes_a_get_and_temporary_redirect_keeps_the_post() {
    let storage = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/result"))
        .respond_with(ResponseTemplate::new(200))
        .mount(&storage)
        .await;
    Mock::given(method("POST"))
        .and(path("/upload"))
        .respond_with(ResponseTemplate::new(201))
        .mount(&storage)
        .await;
    let redirects = VendorRedirects::new(AddressPolicy::AnyAddress).unwrap();
    let mut headers = HeaderMap::new();
    headers.insert(header::CONTENT_TYPE, "application/json".parse().unwrap());
    let body = Bytes::from_static(b"{\"a\":1}");

    let got = redirects
        .follow(
            &asked(),
            &Method::POST,
            &headers,
            &body,
            answer(303, Some(&format!("{}/result", storage.uri()))),
        )
        .await
        .unwrap();
    assert_eq!(got.status(), StatusCode::OK);
    let kept = redirects
        .follow(
            &asked(),
            &Method::POST,
            &headers,
            &body,
            answer(307, Some(&format!("{}/upload", storage.uri()))),
        )
        .await
        .unwrap();
    assert_eq!(kept.status(), StatusCode::CREATED);

    let sent = storage.received_requests().await.unwrap();
    assert_eq!(sent[0].method.as_str(), "GET");
    assert!(sent[0].body.is_empty());
    assert!(!sent[0].headers.contains_key("content-type"));
    assert_eq!(sent[1].method.as_str(), "POST");
    assert_eq!(sent[1].body, body.to_vec());
}

/// Anything but a vendor's redirect comes back as it is: an ordinary
/// answer, a 3xx with no `Location`, and the connector's own errors.
#[tokio::test]
async fn other_answers_are_not_followed() {
    let redirects = VendorRedirects::new(AddressPolicy::PublicOnly).unwrap();
    for response in [
        answer(200, None),
        answer(304, Some("https://storage.example.com/file")),
        answer(302, None),
    ] {
        let status = response.status();
        let back = redirects
            .follow(
                &asked(),
                &Method::GET,
                &HeaderMap::new(),
                &Bytes::new(),
                response,
            )
            .await
            .unwrap();
        assert_eq!(back.status(), status);
    }
    let mut connector_error = answer(302, Some("https://storage.example.com/file"));
    connector_error.headers_mut().insert(
        connector_client::wire::ERROR_HEADER,
        "invalid".parse().unwrap(),
    );
    let back = redirects
        .follow(
            &asked(),
            &Method::GET,
            &HeaderMap::new(),
            &Bytes::new(),
            connector_error,
        )
        .await
        .unwrap();
    assert_eq!(back.status(), StatusCode::FOUND);
}
