//! The `Transport` contract.

use bytes::Bytes;
use connector_core::ports::outbound::Transport;
use http_body_util::BodyExt;
use url::Url;

/// Where a transport suite sends its requests.
pub struct TransportEnv {
    /// Answers 200 with `ok_body`, buffered and streamed alike.
    pub ok: Url,
    /// The body `ok` answers with.
    pub ok_body: Bytes,
    /// Answers 302 with a `Location`: the transport returns the 302 as-is,
    /// never following it.
    pub redirecting: Url,
    /// Each names a private, loopback, link-local or internal address: refused
    /// before anything is sent.
    pub private: Vec<Url>,
}

impl TransportEnv {
    /// Addresses every transport must refuse: loopback, RFC 1918, link-local
    /// (cloud metadata), unspecified, IPv6 loopback and unique-local, plus
    /// CGNAT, IPv6 link-local, an IPv4-mapped private address and
    /// `localhost`.
    pub fn private_addresses() -> Vec<Url> {
        [
            "https://127.0.0.1/",
            "https://127.1.2.3/",
            "https://10.0.0.1/",
            "https://172.16.0.1/",
            "https://192.168.1.1/",
            "https://169.254.169.254/latest/meta-data/",
            "https://100.64.0.1/",
            "https://0.0.0.0/",
            "https://[::1]/",
            "https://[::]/",
            "https://[fd00::1]/",
            "https://[fe80::1]/",
            "https://[::ffff:10.0.0.1]/",
            "https://localhost/",
        ]
        .into_iter()
        .map(|u| Url::parse(u).expect("a fixed URL parses"))
        .collect()
    }
}

fn get(url: &Url) -> http::Request<Bytes> {
    http::Request::get(url.as_str())
        .body(Bytes::new())
        .expect("a GET builds")
}

/// `send` and `stream` deliver `ok`; a redirect comes back unfollowed; every
/// private address is refused.
pub async fn transport<T: Transport + ?Sized>(transport: &T, env: &TransportEnv) {
    // send delivers ok
    let res = transport
        .send(get(&env.ok))
        .await
        .unwrap_or_else(|e| panic!("transport: send ok: {e}"));
    assert_eq!(res.status(), 200, "transport: send ok: status");
    assert_eq!(res.body(), &env.ok_body, "transport: send ok: body");

    // stream delivers ok
    let res = transport
        .stream(get(&env.ok))
        .await
        .unwrap_or_else(|e| panic!("transport: stream ok: {e}"));
    assert_eq!(res.status(), 200, "transport: stream ok: status");
    let body = res
        .into_body()
        .collect()
        .await
        .unwrap_or_else(|e| panic!("transport: stream ok: body: {e}"))
        .to_bytes();
    assert_eq!(body, env.ok_body, "transport: stream ok: body");

    // a redirect comes back unfollowed, buffered and streamed
    let res = transport
        .send(get(&env.redirecting))
        .await
        .unwrap_or_else(|e| panic!("transport: send redirect: {e}"));
    assert_eq!(res.status(), 302, "transport: send redirect: followed");
    assert!(
        res.headers().contains_key(http::header::LOCATION),
        "transport: send redirect: Location kept"
    );
    let res = transport
        .stream(get(&env.redirecting))
        .await
        .unwrap_or_else(|e| panic!("transport: stream redirect: {e}"));
    assert_eq!(res.status(), 302, "transport: stream redirect: followed");

    // private addresses are refused
    assert!(
        !env.private.is_empty(),
        "transport: private: no addresses to check"
    );
    for url in &env.private {
        assert!(
            transport.send(get(url)).await.is_err(),
            "transport: private: send reached {url}"
        );
        assert!(
            transport.stream(get(url)).await.is_err(),
            "transport: private: stream reached {url}"
        );
    }
}

#[cfg(test)]
mod test;
