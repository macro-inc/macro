//! A reqwest client that reaches only the addresses an [`AddressPolicy`]
//! allows. The check runs on the addresses reqwest actually connects to (its
//! DNS resolver), so a name cannot answer public once and private the next
//! time. IP-literal hosts never reach a resolver and are checked by
//! [`check_url`]. System proxies are ignored, since a proxy would resolve the
//! name instead of us.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use url::{Host, Url};

use crate::AddressPolicy;

#[cfg(test)]
mod test;

/// The URL names a host the policy refuses.
#[derive(Debug, thiserror::Error)]
#[error("refusing to connect to `{host}`: not a public address")]
pub struct RefusedAddress {
    /// The refused host.
    pub host: String,
}

/// Refuse a URL whose host is an IP literal the policy does not allow.
/// Named hosts are checked when they resolve.
pub fn check_url(policy: AddressPolicy, url: &Url) -> Result<(), RefusedAddress> {
    let address = match url.host() {
        Some(Host::Ipv4(address)) => IpAddr::V4(address),
        Some(Host::Ipv6(address)) => IpAddr::V6(address),
        Some(Host::Domain(_)) | None => return Ok(()),
    };
    if policy.allows(address) {
        Ok(())
    } else {
        Err(RefusedAddress {
            host: address.to_string(),
        })
    }
}

/// A client builder with the guarded resolver, no system proxy, and no
/// redirects. Callers add their own redirect policy and timeouts.
pub fn client_builder(policy: AddressPolicy) -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .dns_resolver(Arc::new(GuardedResolver { policy }))
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
}

/// The resolver: an answer containing any refused address is refused whole.
struct GuardedResolver {
    policy: AddressPolicy,
}

impl Resolve for GuardedResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let policy = self.policy;
        Box::pin(async move {
            // reqwest replaces the port with the URL's before connecting.
            let addresses = tokio::net::lookup_host((name.as_str(), 0)).await?;
            let addresses = screen(policy, name.as_str(), addresses.collect())?;
            Ok(Box::new(addresses.into_iter()) as Addrs)
        })
    }
}

/// Pass `addresses` only if the policy allows every one of them.
fn screen(
    policy: AddressPolicy,
    host: &str,
    addresses: Vec<SocketAddr>,
) -> Result<Vec<SocketAddr>, RefusedAddress> {
    match addresses
        .iter()
        .find(|address| !policy.allows(address.ip()))
    {
        Some(refused) => {
            tracing::warn!(
                host,
                address = %refused.ip(),
                "refusing a connection to a non-public address"
            );
            Err(RefusedAddress {
                host: host.to_owned(),
            })
        }
        None => Ok(addresses),
    }
}
