//! The transport's DNS resolver. reqwest connects only to the addresses it
//! returns, so a name can't answer public when checked and private when
//! connected to.

use std::fmt;
use std::net::{IpAddr, SocketAddr};

use connector_core::model::BoxError;
use hickory_resolver::TokioResolver;
use hickory_resolver::config::LookupIpStrategy;
use hickory_resolver::net::NetError;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};

/// Resolves names with the system's DNS configuration and refuses any name
/// with an answer that is not a public address.
#[derive(Clone)]
pub(super) struct PublicResolver {
    dns: TokioResolver,
    /// Fixed answers that replace DNS for these names; still screened.
    #[cfg(test)]
    pub(super) answers: std::collections::HashMap<String, Vec<IpAddr>>,
}

impl PublicResolver {
    pub(super) fn new() -> Result<Self, NetError> {
        let mut builder = TokioResolver::builder_tokio()?;
        // Ask for both families, so a private address in either is seen.
        builder.options_mut().ip_strategy = LookupIpStrategy::Ipv4AndIpv6;
        Ok(Self {
            dns: builder.build()?,
            #[cfg(test)]
            answers: std::collections::HashMap::new(),
        })
    }

    async fn lookup(&self, name: &str) -> Result<Vec<IpAddr>, BoxError> {
        #[cfg(test)]
        if let Some(answer) = self.answers.get(name) {
            return Ok(answer.clone());
        }

        // A trailing dot makes the name absolute, so the resolver never tries
        // it under the host's search domains (which name internal hosts).
        let absolute = if name.ends_with('.') {
            name.to_owned()
        } else {
            format!("{name}.")
        };
        let answer = self.dns.lookup_ip(absolute).await?;
        Ok(answer.iter().collect())
    }
}

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        let resolver = self.clone();
        Box::pin(async move {
            let addresses = resolver.lookup(name.as_str()).await?;
            let addresses = screen(name.as_str(), addresses)?;
            // Port 0: reqwest puts the URL's port in before connecting.
            let addresses: Addrs = Box::new(
                addresses
                    .into_iter()
                    .map(|address| SocketAddr::new(address, 0)),
            );
            Ok(addresses)
        })
    }
}

/// A name refused because it resolved to an address that is not public.
#[derive(Debug)]
pub(super) struct RefusedHost {
    pub(super) host: String,
}

impl fmt::Display for RefusedHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} resolves to an address that is not on the public internet",
            self.host
        )
    }
}

impl std::error::Error for RefusedHost {}

/// Passes `addresses` only if every one is public: one private address
/// refuses the whole name, so a connection never falls back to it.
pub(super) fn screen(host: &str, addresses: Vec<IpAddr>) -> Result<Vec<IpAddr>, RefusedHost> {
    let refused = addresses
        .iter()
        .find(|address| egress_guard::is_blocked_ip(**address));
    match refused {
        Some(address) => {
            tracing::warn!(host, %address, "refusing a host that resolves to a non-public address");
            Err(RefusedHost {
                host: host.to_owned(),
            })
        }
        None => Ok(addresses),
    }
}
