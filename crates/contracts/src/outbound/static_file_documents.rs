//! Packet PDFs kept as static files.
//!
//! A file's id is never sent to a browser: the service reads the bytes here
//! and serves them itself, after checking who is asking.

use async_trait::async_trait;
use bytes::Bytes;
use rootcause::{Report, compat::IntoRootcause};
use static_file_service_client::StaticFileServiceClient;

use crate::domain::ports::DocumentFiles;
use crate::domain::service::MAX_DOCUMENT_BYTES;

/// What every packet document is stored as.
const PDF_CONTENT_TYPE: &str = "application/pdf";

/// Packet PDFs in the static file service.
#[derive(Clone)]
pub struct StaticFileDocuments {
    client: StaticFileServiceClient,
}

impl StaticFileDocuments {
    /// Documents over this client.
    pub fn new(client: StaticFileServiceClient) -> Self {
        Self { client }
    }
}

#[async_trait]
impl DocumentFiles for StaticFileDocuments {
    #[tracing::instrument(name = "contracts.files.put", skip_all, fields(bytes = bytes.len()), err)]
    async fn put(&self, owner: &str, name: &str, bytes: Bytes) -> Result<String, Report> {
        let stored = self
            .client
            .put_named_bytes_for_user(owner, &format!("{name}.pdf"), bytes, PDF_CONTENT_TYPE)
            .await
            .map_err(|error| error.into_rootcause())?;
        Ok(stored.id)
    }

    #[tracing::instrument(name = "contracts.files.read", skip_all, err)]
    async fn read(&self, file_id: &str) -> Result<Bytes, Report> {
        self.client
            .read_file_bounded(file_id, MAX_DOCUMENT_BYTES)
            .await
            .map_err(|error| error.into_rootcause())
    }

    #[tracing::instrument(name = "contracts.files.delete", skip_all, err)]
    async fn delete(&self, file_id: &str) -> Result<(), Report> {
        self.client
            .delete_file(file_id)
            .await
            .map(|_| ())
            .map_err(|error| error.into_rootcause())
    }
}
