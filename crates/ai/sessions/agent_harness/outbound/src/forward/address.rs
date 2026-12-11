//! Strict private-network validation and discovery for peer replica RPC addresses.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use agent_session_core::model::ReplicaAddress;

/// Which TCP port a peer replica's advertised internal RPC URL must use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExpectedPort {
    /// Require the exact configured internal RPC port (production default: 8449).
    Exact(u16),
    /// Allow any non-zero port (used only by multi-replica loopback tests binding `:0`).
    #[cfg(any(test, feature = "test-utils"))]
    AnyNonZero,
}

impl ExpectedPort {
    fn matches(self, port: u16) -> bool {
        match self {
            Self::Exact(expected) => port != 0 && port == expected,
            #[cfg(any(test, feature = "test-utils"))]
            Self::AnyNonZero => port != 0,
        }
    }
}

/// Validation policy applied to peer replica mTLS gRPC endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerAddressPolicy {
    /// Required TCP port on the peer endpoint.
    pub expected_port: ExpectedPort,
    /// Whether loopback (`127.0.0.0/8`, `::1`) is accepted.
    ///
    /// Enabled only in `Environment::Local` and tests; rejected in `Develop`
    /// and `Production` so a poisoned DB row cannot direct a replica to dial
    /// its own loopback interface.
    pub allow_loopback: bool,
}

impl PeerAddressPolicy {
    /// Policy for deployed (`Develop` / `Production`) replicas: exact port, no loopback.
    #[must_use]
    pub const fn deployed(port: u16) -> Self {
        Self {
            expected_port: ExpectedPort::Exact(port),
            allow_loopback: false,
        }
    }

    /// Policy for local development stacks: exact port, loopback allowed.
    #[must_use]
    pub const fn local(port: u16) -> Self {
        Self {
            expected_port: ExpectedPort::Exact(port),
            allow_loopback: true,
        }
    }

    /// Test-only policy accepting loopback and any non-zero ephemeral port.
    #[cfg(any(test, feature = "test-utils"))]
    #[must_use]
    pub const fn test_any_port() -> Self {
        Self {
            expected_port: ExpectedPort::AnyNonZero,
            allow_loopback: true,
        }
    }
}

/// A validated peer mTLS gRPC endpoint (`https://<private-ip>:<port>`).
///
/// Guarantees:
/// - Scheme is strictly `https` (no userinfo, path, query, or fragment).
/// - Host is a parsed IP literal (never a DNS hostname, eliminating DNS SSRF).
/// - IP is private RFC1918, RFC6598 CGNAT, IPv6 ULA (`fc00::/7`), or (when
///   enabled by [`PeerAddressPolicy::allow_loopback`]) loopback (`127.0.0.0/8`,
///   `::1`); public IPs, unspecified (`0.0.0.0`, `::`), multicast, broadcast,
///   IPv4-mapped IPv6, and link-local/IMDS (`169.254.0.0/16`, `fe80::/10`) are
///   rejected.
/// - Port matches the expected internal RPC port.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedPeerAddress {
    socket_addr: SocketAddr,
    url: String,
}

impl ValidatedPeerAddress {
    /// The parsed `SocketAddr` for channel caching and self-dial protection.
    #[must_use]
    pub const fn socket_addr(&self) -> SocketAddr {
        self.socket_addr
    }

    /// Canonical `https://<ip>:<port>` (or `https://[<ipv6>]:<port>`) URL.
    #[must_use]
    pub fn as_url(&self) -> &str {
        &self.url
    }

    /// Wrap as a [`ReplicaAddress`] for heartbeat publication.
    #[must_use]
    pub fn to_replica_address(&self) -> ReplicaAddress {
        ReplicaAddress::new(self.url.clone())
    }
}

/// Why an advertised `harness_replica.address` was rejected before dialing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InvalidPeerAddress {
    /// The value did not parse as a URL.
    #[error("peer address is not a valid URL: {0}")]
    MalformedUrl(String),
    /// Scheme was not `https`.
    #[error("peer address must use https scheme")]
    NonHttpsScheme,
    /// Userinfo (`user:pass@`) is forbidden.
    #[error("peer address must not contain userinfo")]
    UserinfoForbidden,
    /// Path, query string, or fragment is forbidden.
    #[error("peer address must not contain a path, query, or fragment")]
    PathQueryOrFragmentForbidden,
    /// Host was missing or a DNS name instead of an IP literal.
    #[error("peer address host must be a private IP literal, not a hostname")]
    NonIpHost,
    /// IP address is outside the allowed private/loopback ranges.
    #[error("peer address IP {0} is not an allowed private address")]
    DisallowedIp(IpAddr),
    /// Port was missing or did not match the expected internal RPC port.
    #[error("peer address port {port:?} does not match expected internal RPC port")]
    InvalidPort {
        /// The parsed port, if one was specified.
        port: Option<u16>,
    },
    /// Advertised IP family does not match the bound TCP listener family.
    #[error("peer address family ({address}) does not match listener family ({listener})")]
    AddressFamilyMismatch {
        /// Advertised address family (`IPv4` or `IPv6`).
        address: &'static str,
        /// Bound listener family (`IPv4` or `IPv6`).
        listener: &'static str,
    },
}

/// Format a [`SocketAddr`] as a canonical internal RPC [`ReplicaAddress`].
#[must_use]
pub fn format_replica_address(addr: SocketAddr) -> ReplicaAddress {
    ReplicaAddress::new(format!("https://{addr}"))
}

/// Validate a raw peer address string against `policy` before dialing or advertising it.
pub fn validate_peer_address(
    raw: &str,
    policy: PeerAddressPolicy,
) -> Result<ValidatedPeerAddress, InvalidPeerAddress> {
    let parsed = url::Url::parse(raw)
        .map_err(|error| InvalidPeerAddress::MalformedUrl(error.to_string()))?;
    if parsed.scheme() != "https" {
        return Err(InvalidPeerAddress::NonHttpsScheme);
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(InvalidPeerAddress::UserinfoForbidden);
    }
    if parsed.path() != "/" || parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(InvalidPeerAddress::PathQueryOrFragmentForbidden);
    }
    let ip = match parsed.host() {
        Some(url::Host::Ipv4(v4)) => IpAddr::V4(v4),
        Some(url::Host::Ipv6(v6)) => IpAddr::V6(v6),
        Some(url::Host::Domain(_)) | None => return Err(InvalidPeerAddress::NonIpHost),
    };
    if !is_allowed_peer_ip(ip, policy.allow_loopback) {
        return Err(InvalidPeerAddress::DisallowedIp(ip));
    }
    let port = parsed.port();
    let Some(port) = port.filter(|&port| policy.expected_port.matches(port)) else {
        return Err(InvalidPeerAddress::InvalidPort { port });
    };
    let socket_addr = SocketAddr::new(ip, port);
    let canonical = format!("https://{socket_addr}");
    // Reject trailing slashes, non-canonical host encodings, or implicit default ports.
    if raw != canonical {
        return Err(InvalidPeerAddress::PathQueryOrFragmentForbidden);
    }
    Ok(ValidatedPeerAddress {
        socket_addr,
        url: canonical,
    })
}

/// Verify that an advertised peer address uses the same IP family as the bound
/// TCP listener (`0.0.0.0:<port>` is IPv4-only and cannot accept IPv6 peers).
pub fn validate_advertised_address_for_listener(
    raw: &str,
    listener_addr: SocketAddr,
    policy: PeerAddressPolicy,
) -> Result<ValidatedPeerAddress, InvalidPeerAddress> {
    let validated = validate_peer_address(raw, policy)?;
    if validated.socket_addr().is_ipv4() != listener_addr.is_ipv4() {
        return Err(InvalidPeerAddress::AddressFamilyMismatch {
            address: if validated.socket_addr().is_ipv4() {
                "IPv4"
            } else {
                "IPv6"
            },
            listener: if listener_addr.is_ipv4() {
                "IPv4"
            } else {
                "IPv6"
            },
        });
    }
    Ok(validated)
}

/// Discover this replica's private IP matching `listener_addr`'s IP family via
/// a UDP connect to `database_url` (sending no packets and requiring no ECS
/// metadata secrets), then validate the resulting `https://<ip>:<port>` URL.
///
/// Properly handles IPv4 literals, bracketed IPv6 literals (`[::1]`), and
/// dual-stack hostnames (`localhost` / dual-stack RDS) by selecting a target
/// matching `listener_addr`'s IP family instead of blindly taking the first
/// DNS answer.
pub async fn discover_replica_address(
    database_url: &str,
    listener_addr: SocketAddr,
    policy: PeerAddressPolicy,
) -> Result<ValidatedPeerAddress, rootcause::Report> {
    let database = url::Url::parse(database_url)?;
    let db_port = database.port().unwrap_or(5432);
    let resolved: Vec<SocketAddr> = match database.host() {
        Some(url::Host::Ipv4(v4)) => vec![SocketAddr::new(IpAddr::V4(v4), db_port)],
        Some(url::Host::Ipv6(v6)) => vec![SocketAddr::new(IpAddr::V6(v6), db_port)],
        Some(url::Host::Domain(domain)) => {
            tokio::net::lookup_host((domain, db_port)).await?.collect()
        }
        None => {
            return Err(rootcause::report!(
                "database host required for replica address discovery"
            ));
        }
    };

    if resolved.is_empty() {
        return Err(rootcause::report!(
            "database address required for replica address discovery"
        ));
    }

    let remote = select_remote_for_listener(&resolved, listener_addr, policy.allow_loopback)?;
    let bind = if remote.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let socket = tokio::net::UdpSocket::bind(bind).await?;
    socket.connect(remote).await?;
    let local = SocketAddr::new(socket.local_addr()?.ip(), listener_addr.port());
    let formatted = format_replica_address(local);
    let validated =
        validate_advertised_address_for_listener(formatted.as_str(), listener_addr, policy)?;
    Ok(validated)
}

fn select_remote_for_listener(
    resolved: &[SocketAddr],
    listener_addr: SocketAddr,
    allow_loopback: bool,
) -> Result<SocketAddr, rootcause::Report> {
    if listener_addr.is_ipv4() {
        if let Some(&v4) = resolved.iter().find(|addr| addr.is_ipv4()) {
            return Ok(v4);
        }
        // Local stacks sometimes specify `postgres://[::1]:5432/...` while the
        // RPC listener is bound on IPv4 `0.0.0.0`. Map IPv6 loopback to IPv4
        // loopback so the advertised address stays reachable on the IPv4 listener.
        if allow_loopback && resolved.iter().all(|addr| addr.ip().is_loopback()) {
            return Ok(SocketAddr::new(
                IpAddr::V4(Ipv4Addr::LOCALHOST),
                resolved[0].port(),
            ));
        }
        return Err(rootcause::report!(
            "internal RPC listener is IPv4-only ({listener_addr}) but database host resolved only to IPv6"
        ));
    }
    if let Some(&v6) = resolved.iter().find(|addr| addr.is_ipv6()) {
        return Ok(v6);
    }
    if allow_loopback && resolved.iter().all(|addr| addr.ip().is_loopback()) {
        return Ok(SocketAddr::new(
            IpAddr::V6(Ipv6Addr::LOCALHOST),
            resolved[0].port(),
        ));
    }
    Err(rootcause::report!(
        "internal RPC listener is IPv6-only ({listener_addr}) but database host resolved only to IPv4"
    ))
}

fn is_allowed_peer_ip(ip: IpAddr, allow_loopback: bool) -> bool {
    match ip {
        IpAddr::V4(v4) => is_allowed_ipv4(v4, allow_loopback),
        IpAddr::V6(v6) => is_allowed_ipv6(v6, allow_loopback),
    }
}

fn is_allowed_ipv4(ip: Ipv4Addr, allow_loopback: bool) -> bool {
    if ip.is_unspecified()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_link_local()
        || ip.is_documentation()
    {
        return false;
    }
    let octets = ip.octets();
    let is_cgnat = octets[0] == 100 && (octets[1] & 0b1100_0000) == 64;
    ip.is_private() || is_cgnat || (allow_loopback && ip.is_loopback())
}

fn is_allowed_ipv6(ip: Ipv6Addr, allow_loopback: bool) -> bool {
    if ip.is_unspecified() || ip.is_multicast() || ip.to_ipv4_mapped().is_some() {
        return false;
    }
    let first = ip.segments()[0];
    let is_link_local = (first & 0xffc0) == 0xfe80;
    if is_link_local {
        return false;
    }
    let is_ula = (first & 0xfe00) == 0xfc00;
    is_ula || (allow_loopback && ip.is_loopback())
}
