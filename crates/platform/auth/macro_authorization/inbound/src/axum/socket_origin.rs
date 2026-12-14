use ::axum::http::{
    HeaderMap, HeaderValue,
    header::{ORIGIN, SEC_WEBSOCKET_VERSION, UPGRADE},
    request::Parts,
};

/// A WebSocket handshake a browser opened with the session cookie from a page
/// that is not Macro's: cross-site WebSocket hijacking.
///
/// Browsers apply no CORS to sockets and send the cookie with the handshake,
/// so without this check any page the cookie travels from (another
/// `macro.com` host such as a file host, or any site where the cookie is
/// `SameSite=None`) could read and write a user's live data. Browsers always
/// send `Origin` on a handshake and pages can't forge it. Allowed: Macro's web
/// origins and native webviews (`macro_cors::is_app_origin`), a page this
/// host served (a local stack's proxy or a tunnel to it), and handshakes
/// with no `Origin`, which come from clients that are not browsers. An
/// explicit token (query, bearer, API key) is not ambient, so a page holding
/// one gains nothing here and is not checked.
pub(super) fn foreign_socket_origin(parts: &Parts) -> Option<&HeaderValue> {
    if !is_websocket_handshake(&parts.headers) {
        return None;
    }
    let origin = parts.headers.get(ORIGIN)?;
    let Ok(text) = origin.to_str() else {
        return Some(origin);
    };
    if macro_cors::is_app_origin(text)
        || macro_cors::is_same_host_origin(text, &parts.headers, &parts.uri)
    {
        return None;
    }
    Some(origin)
}

/// An HTTP/1.1 `Upgrade: websocket` or an HTTP/2 extended CONNECT handshake,
/// which both carry `Sec-WebSocket-Version`.
fn is_websocket_handshake(headers: &HeaderMap) -> bool {
    headers.contains_key(SEC_WEBSOCKET_VERSION)
        || headers.get_all(UPGRADE).iter().any(|value| {
            value
                .as_bytes()
                .split(|byte| *byte == b',')
                .any(|token| token.trim_ascii().eq_ignore_ascii_case(b"websocket"))
        })
}
