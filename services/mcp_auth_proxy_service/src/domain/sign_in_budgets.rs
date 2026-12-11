//! How many sign-in codes one caller may have the broker email.
//!
//! The broker asks the authentication service for a code server to server, so
//! that service and the edge in front of it see the broker's own address, not
//! the caller's, and its limits count each address a code goes to, never who
//! asked. These budgets are the only count of a caller's own requests.

#[cfg(test)]
mod test;

use std::{
    fmt,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    time::Duration,
};

use super::service::PENDING_AUTH_TTL;

/// Code requests one network may make in a short burst.
const NETWORK_BURST: SignInBudgetLimit = SignInBudgetLimit {
    max: 5,
    window: Duration::from_secs(10 * 60),
};

/// Code requests one network may make in a day.
const NETWORK_DAILY: SignInBudgetLimit = SignInBudgetLimit {
    max: 20,
    window: Duration::from_secs(24 * 60 * 60),
};

/// Code requests one sign-in may make before it lapses: a mistyped address
/// or two, not a list of them.
const SESSION: SignInBudgetLimit = SignInBudgetLimit {
    max: 3,
    window: PENDING_AUTH_TTL,
};

/// IPv6 bits that name one subscriber's network; the rest are theirs to pick.
const IPV6_NETWORK_PREFIX_BITS: u32 = 64;

/// The network a request came from, as the load balancer saw it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallerNetwork {
    /// One IPv4 address.
    V4(Ipv4Addr),
    /// The /64 an IPv6 address is in, since one subscriber holds every
    /// address in it.
    V6(Ipv6Addr),
    /// The request named no address. Such requests share one budget.
    Unknown,
}

impl CallerNetwork {
    /// The network of `address`, or [`CallerNetwork::Unknown`] without one.
    pub fn of(address: Option<IpAddr>) -> Self {
        match address.map(|address| address.to_canonical()) {
            Some(IpAddr::V4(address)) => Self::V4(address),
            Some(IpAddr::V6(address)) => {
                let network_mask = u128::MAX << (128 - IPV6_NETWORK_PREFIX_BITS);
                Self::V6(Ipv6Addr::from(u128::from(address) & network_mask))
            }
            None => Self::Unknown,
        }
    }
}

impl fmt::Display for CallerNetwork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::V4(address) => write!(f, "{address}"),
            Self::V6(network) => write!(f, "{network}/{IPV6_NETWORK_PREFIX_BITS}"),
            Self::Unknown => f.write_str("unknown"),
        }
    }
}

/// What a budget counts code requests of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInBudgetScope {
    /// Every sign-in from one network.
    Network(CallerNetwork),
    /// One pending sign-in, by its session id.
    Session(String),
}

/// At most `max` code requests within `window`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SignInBudgetLimit {
    /// Requests allowed in the window.
    pub max: u16,
    /// How long a window lasts from its first request.
    pub window: Duration,
}

/// One budget a code request spends from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignInBudget {
    /// What is counted.
    pub scope: SignInBudgetScope,
    /// How many are allowed, and over how long.
    pub limit: SignInBudgetLimit,
}

/// Whether a code request fit in every budget it spends from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignInBudgetOutcome {
    /// Every budget had room, and each was spent.
    Spent,
    /// A budget was used up; none was spent.
    Exhausted,
}

/// The budgets a code request in `session_id` from `network` spends: the
/// network's burst and daily ones, and the sign-in's own.
pub fn code_request_budgets(network: CallerNetwork, session_id: &str) -> [SignInBudget; 3] {
    [
        SignInBudget {
            scope: SignInBudgetScope::Network(network),
            limit: NETWORK_BURST,
        },
        SignInBudget {
            scope: SignInBudgetScope::Network(network),
            limit: NETWORK_DAILY,
        },
        SignInBudget {
            scope: SignInBudgetScope::Session(session_id.to_owned()),
            limit: SESSION,
        },
    ]
}
