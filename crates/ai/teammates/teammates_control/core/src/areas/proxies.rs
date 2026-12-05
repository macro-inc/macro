//! The `proxies` area: import residential proxies, read the pool's counts,
//! and serve the waiting line. Its command, outcome and handler are
//! `team_agents`' ([`team_agents_core::proxy_admin`]).

pub use team_agents_core::proxy_admin::{
    ProxyCommand, ProxyCommandKind, ProxyCounts, ProxyLines, ProxyOutcome,
};
