use std::sync::Arc;

use connector_core::model::{ConnectionId, ERROR_HEADER, Error, Scope, Secret};
use http::{HeaderMap, HeaderValue, StatusCode, header};
use url::Url;

use crate::{Answer, ConnectorClient, StaticToken, service_error, strip_hop_by_hop};

fn client(base: &str) -> ConnectorClient {
    ConnectorClient::new(
        Url::parse(base).expect("a URL"),
        Arc::new(StaticToken(Secret("t".into()))),
    )
    .expect("a client")
}

fn marked(kind: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(ERROR_HEADER, HeaderValue::from_str(kind).expect("a header"));
    headers
}

fn answer(status: StatusCode, headers: HeaderMap, body: &[u8]) -> Answer {
    Answer {
        status,
        headers,
        body: bytes::Bytes::copy_from_slice(body),
    }
}

/// Every error the service sends comes back as itself.
#[test]
fn a_marked_answer_is_the_error_its_body_holds() {
    for error in [
        Error::NotFound,
        Error::NeedsReauth(ConnectionId("c1".into())),
        Error::MissingScope {
            needed: vec![Scope("repo".into())],
        },
        Error::RateLimited {
            retry_after_secs: 7,
        },
        Error::Invalid("bad".into()),
        Error::Unavailable,
    ] {
        let body = serde_json::to_vec(&error).expect("json");
        let got = answer(StatusCode::BAD_REQUEST, marked(crate::kind(&error)), &body).check();
        assert_eq!(got, Err(error));
    }
}

#[test]
fn a_marked_answer_without_an_error_body_is_read_by_its_kind() {
    let cases = [
        ("not_found", Error::NotFound),
        (
            "needs_reauth",
            Error::NeedsReauth(ConnectionId(String::new())),
        ),
        ("missing_scope", Error::MissingScope { needed: vec![] }),
        ("unavailable", Error::Unavailable),
        ("something_new", Error::Unavailable),
    ];
    for (kind, want) in cases {
        assert_eq!(
            service_error(StatusCode::CONFLICT, &marked(kind), b"<html>"),
            Some(want),
            "{kind}"
        );
    }
    let mut headers = marked("rate_limited");
    headers.insert(header::RETRY_AFTER, HeaderValue::from_static("9"));
    assert_eq!(
        service_error(StatusCode::TOO_MANY_REQUESTS, &headers, b""),
        Some(Error::RateLimited {
            retry_after_secs: 9
        })
    );
    assert!(matches!(
        service_error(StatusCode::BAD_REQUEST, &marked("invalid"), b""),
        Some(Error::Invalid(_))
    ));
}

#[test]
fn an_unmarked_answer_is_judged_by_its_status() {
    let none = HeaderMap::new();
    assert_eq!(answer(StatusCode::OK, none.clone(), b"[]").check(), Ok(()));
    assert_eq!(
        answer(StatusCode::NO_CONTENT, none.clone(), b"").check(),
        Ok(())
    );
    for status in [StatusCode::NOT_FOUND, StatusCode::METHOD_NOT_ALLOWED] {
        assert_eq!(
            answer(status, none.clone(), b"").check(),
            Err(Error::NotFound)
        );
    }
    assert_eq!(
        answer(StatusCode::TOO_MANY_REQUESTS, none.clone(), b"").check(),
        Err(Error::RateLimited {
            retry_after_secs: 1
        })
    );
    for status in [
        StatusCode::BAD_GATEWAY,
        StatusCode::SERVICE_UNAVAILABLE,
        StatusCode::INTERNAL_SERVER_ERROR,
        StatusCode::FOUND,
    ] {
        assert_eq!(
            answer(status, none.clone(), b"").check(),
            Err(Error::Unavailable),
            "{status}"
        );
    }
}

#[test]
fn proxy_paths_go_byte_for_byte_under_the_route() {
    let id = ConnectionId("c 1/x".into());
    for (base, path, want) in [
        (
            "http://svc:8080",
            "/v1/users?q=a%20b&x=1",
            "/connections/c%201%2Fx/proxy/v1/users?q=a%20b&x=1",
        ),
        ("http://svc:8080/", "/", "/connections/c%201%2Fx/proxy/"),
        (
            "http://svc/prefix/",
            "/a%2Fb",
            "/prefix/connections/c%201%2Fx/proxy/a%2Fb",
        ),
    ] {
        let uri: http::Uri = path.parse().expect("a uri");
        let url = client(base).proxy_url(&id, &uri).expect("a url");
        assert_eq!(&url[url::Position::BeforePath..], want, "{base} {path}");
    }
    let absolute: http::Uri = "https://api.example.com/v2/x?y=1".parse().expect("a uri");
    let url = client("http://svc")
        .proxy_url(&id, &absolute)
        .expect("a url");
    assert_eq!(
        &url[url::Position::BeforePath..],
        "/connections/c%201%2Fx/proxy/v2/x?y=1"
    );
}

/// The URL type would resolve these, and the result could name another
/// route on the service: refused, never sent.
#[test]
fn proxy_paths_a_url_would_rewrite_are_refused() {
    let id = ConnectionId("c1".into());
    for path in [
        "/v1/../admin",
        "/..",
        "/../../connections/c2",
        "/v1/./x",
        "/v1/%2e%2e/admin",
        "/v1/%2E/x",
        "/v1/.%2e/admin",
        "/a?q=\"x\"",
        "/a{b}",
    ] {
        let Ok(uri) = path.parse::<http::Uri>() else {
            continue;
        };
        assert!(
            matches!(
                client("http://svc").proxy_url(&id, &uri),
                Err(Error::Invalid(_))
            ),
            "{path}"
        );
    }
}

#[test]
fn a_base_url_that_is_not_http_is_refused() {
    for base in ["mailto:a@example.com", "ftp://svc/", "data:text/plain,x"] {
        assert!(
            ConnectorClient::new(
                Url::parse(base).expect("a URL"),
                Arc::new(StaticToken(Secret("t".into())))
            )
            .is_err(),
            "{base}"
        );
    }
}

#[test]
fn hop_by_hop_headers_and_those_connection_names_are_dropped() {
    let mut headers = HeaderMap::new();
    headers.insert(header::CONNECTION, HeaderValue::from_static("close, x-hop"));
    headers.insert("x-hop", HeaderValue::from_static("1"));
    headers.insert(
        header::TRANSFER_ENCODING,
        HeaderValue::from_static("chunked"),
    );
    headers.insert("keep-alive", HeaderValue::from_static("5"));
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("text/plain"));
    strip_hop_by_hop(&mut headers);
    let left: Vec<_> = headers.keys().map(|k| k.as_str()).collect();
    assert_eq!(left, ["content-type"]);
}

#[test]
fn the_mcp_url_is_the_proxys_root() {
    let url = client("http://svc:8080/prefix").mcp_url(&ConnectionId("c 1".into()));
    assert_eq!(
        url.as_str(),
        "http://svc:8080/prefix/connections/c%201/proxy/"
    );
}
