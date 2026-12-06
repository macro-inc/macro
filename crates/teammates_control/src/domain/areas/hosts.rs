//! The `hosts` area: list the Firecracker hosts, register one, and edit a
//! host's admission and overcommit settings. Its command, outcome and
//! handler are `hosted_runtimes`' ([`hosted_runtimes::domain::host_admin`]).

pub use hosted_runtimes::domain::host_admin::{
    HostCommand, HostCommandKind, HostOutcome, HostSettings, HostState,
};
