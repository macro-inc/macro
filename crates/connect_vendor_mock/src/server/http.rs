//! One request as the mock reads it, and the responses it builds.

use axum::{
    body::{Body, Bytes},
    http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header},
    response::Response,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde_json::Value;
use url::form_urlencoded;

pub(crate) struct Incoming {
    pub method: Method,
    pub path: String,
    pub query: Vec<(String, String)>,
    pub headers: HeaderMap,
    pub body: Bytes,
}

impl Incoming {
    pub fn header(&self, name: HeaderName) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }

    /// The body's fields: a form, or a JSON object's string fields (some
    /// vendors' token endpoints take JSON).
    pub fn body_params(&self) -> Vec<(String, String)> {
        let json = self
            .header(header::CONTENT_TYPE)
            .is_some_and(|content_type| content_type.starts_with("application/json"));
        if !json {
            return parse_form(&self.body);
        }
        let Ok(Value::Object(fields)) = serde_json::from_slice(&self.body) else {
            return Vec::new();
        };
        fields
            .into_iter()
            .filter_map(|(key, value)| Some((key, value.as_str()?.to_owned())))
            .collect()
    }

    pub fn bearer(&self) -> Option<&str> {
        let (scheme, token) = self.header(header::AUTHORIZATION)?.split_once(' ')?;
        scheme.eq_ignore_ascii_case("Bearer").then(|| token.trim())
    }

    /// `Authorization: Basic` credentials, form-decoded as RFC 6749 2.3.1 has
    /// clients encode them.
    pub fn basic(&self) -> Option<(String, String)> {
        let (scheme, encoded) = self.header(header::AUTHORIZATION)?.split_once(' ')?;
        if !scheme.eq_ignore_ascii_case("Basic") {
            return None;
        }
        let decoded = String::from_utf8(STANDARD.decode(encoded.trim()).ok()?).ok()?;
        let (id, secret) = decoded.split_once(':')?;
        Some((form_decode(id), form_decode(secret)))
    }

    pub fn accepts_json(&self) -> bool {
        self.header(header::ACCEPT)
            .is_some_and(|accept| accept.contains("application/json"))
    }
}

pub(crate) fn parse_form(input: &[u8]) -> Vec<(String, String)> {
    form_urlencoded::parse(input).into_owned().collect()
}

fn form_decode(value: &str) -> String {
    form_urlencoded::parse(value.as_bytes())
        .next()
        .map(|(key, _)| key.into_owned())
        .unwrap_or_default()
}

/// Undoes percent-encoding in one path segment.
pub(crate) fn percent_decode(segment: &str) -> String {
    let bytes = segment.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = (bytes[at] == b'%')
            .then(|| segment.get(at + 1..at + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                decoded.push(byte);
                at += 3;
            }
            None => {
                decoded.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The first value of `name`.
pub(crate) fn param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.as_str())
}

/// A status from a profile or a fault; 500 when it isn't one.
pub(crate) fn status(code: u16) -> StatusCode {
    StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR)
}

pub(crate) fn body(code: u16, content_type: &str, body: impl Into<Body>) -> Response {
    let mut response = Response::new(body.into());
    *response.status_mut() = status(code);
    set_header(&mut response, header::CONTENT_TYPE, content_type);
    response
}

pub(crate) fn json(code: u16, value: &Value) -> Response {
    body(code, "application/json", value.to_string())
}

/// A body recorded in a profile: JSON, or plain text when the vendor's
/// answer is a bare string (Trello's `invalid token`).
pub(crate) fn recorded(code: u16, value: &Value) -> Response {
    match value {
        Value::String(text) => body(code, "text/plain; charset=utf-8", text.clone()),
        value => json(code, value),
    }
}

pub(crate) fn empty(code: u16) -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = status(code);
    response
}

/// Sets a header; a value that isn't one is left out, since profiles are
/// checked when loaded.
pub(crate) fn set_header(response: &mut Response, name: HeaderName, value: &str) {
    if let Ok(value) = HeaderValue::from_str(value) {
        response.headers_mut().insert(name, value);
    }
}

/// 405 for a path the mock serves under another method.
pub(crate) fn method_not_allowed(allow: &'static str) -> Response {
    let mut response = empty(405);
    response
        .headers_mut()
        .insert(header::ALLOW, HeaderValue::from_static(allow));
    response
}

#[cfg(test)]
mod test {
    use super::percent_decode;

    #[test]
    fn percent_decoding_leaves_what_is_not_an_escape() {
        assert_eq!(
            percent_decode("mock-doc-1%3AbatchUpdate"),
            "mock-doc-1:batchUpdate"
        );
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("a%zzb"), "a%zzb");
    }
}
