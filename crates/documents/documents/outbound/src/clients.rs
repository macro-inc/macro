//! Owned adapters for the existing document service client handles.

use std::ops::Deref;
use std::sync::Arc;
use sync_service_client::SyncServiceClient;

/// A sync-service handle implementing document-owned storage ports.
#[derive(Clone)]
pub struct SyncServiceDocuments(Arc<SyncServiceClient>);

impl SyncServiceDocuments {
    /// Wrap an existing handle, preserving its client and configuration.
    pub fn new(client: impl Into<Arc<SyncServiceClient>>) -> Self {
        Self(client.into())
    }
}

impl Deref for SyncServiceDocuments {
    type Target = SyncServiceClient;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// A lexical-service handle implementing document-owned content ports.
#[cfg(any(feature = "markdown_init", feature = "axum"))]
#[derive(Clone)]
pub struct LexicalDocuments(Arc<lexical_client::LexicalClient>);

#[cfg(any(feature = "markdown_init", feature = "axum"))]
impl LexicalDocuments {
    /// Wrap an existing handle, preserving its client and configuration.
    pub fn new(client: impl Into<Arc<lexical_client::LexicalClient>>) -> Self {
        Self(client.into())
    }
}

#[cfg(any(feature = "markdown_init", feature = "axum"))]
impl Deref for LexicalDocuments {
    type Target = lexical_client::LexicalClient;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
