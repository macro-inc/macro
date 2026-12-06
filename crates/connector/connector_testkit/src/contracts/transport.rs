//! The `Transport` contract.

use bytes::Bytes;
use connector_core::ports::outbound::Transport;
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
    /// (cloud metadata), unspecified, IPv6 loopback and unique-local.
    pub fn private_addresses() -> Vec<Url> {
        todo!("TransportEnv::private_addresses")
    }
}

/// `send` and `stream` deliver `ok`; a redirect comes back unfollowed; every
/// private address is refused.
pub async fn transport<T: Transport + ?Sized>(transport: &T, env: &TransportEnv) {
    let _ = (transport, env);
    todo!("contracts::transport")
}
