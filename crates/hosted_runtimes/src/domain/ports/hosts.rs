//! Port for the operator's host commands ([`crate::domain::host_admin`]).

use std::future::Future;

use crate::domain::host_admin::{HostSettings, HostState, NewHost};
use crate::domain::models::HostName;

/// What a guarded settings write did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostSettingsWrite {
    /// Written: the host as it now is.
    Written(Box<HostState>),
    /// Not written: the host's settings are no longer the expected ones;
    /// these are its settings now.
    Changed(HostSettings),
    /// No host has the name.
    NotFound,
}

/// Storage of host rows as the operator registers and edits them.
pub trait HostAdminRepo: Send + Sync {
    /// Adapter failure type.
    type Err: std::error::Error + Send + Sync + 'static;

    /// Every host, oldest first.
    fn host_states(&self) -> impl Future<Output = Result<Vec<HostState>, Self::Err>> + Send;

    /// Insert `host`, not admitting, with the measured overcommit defaults;
    /// `None` when a host already has its name.
    fn insert_host(
        &self,
        host: &NewHost,
    ) -> impl Future<Output = Result<Option<HostState>, Self::Err>> + Send;

    /// Replace the host's settings with `settings`, only while they are
    /// `expected`, in one conditional write.
    fn set_host_settings(
        &self,
        host: &HostName,
        expected: &HostSettings,
        settings: &HostSettings,
    ) -> impl Future<Output = Result<HostSettingsWrite, Self::Err>> + Send;
}
